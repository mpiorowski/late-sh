use crate::app::common::text_layout;

use super::{
    compare_span, fit, hug_poi_arrows, inventory_item_tag, land_chip_name, land_map_lines,
    line_rows, meter, rarity_color, scroll_offset, star_rating, wrapped_rows,
};
use crate::app::door::lateania::svc::{InvView, SectionRow};
use crate::app::door::lateania::world::RegionProgress;
use crate::app::door::lateania::worldmap::{MapArrow, Tile};
use ratatui::style::Color;

#[test]
fn prose_wraps_whole_graphemes_within_its_column_budget() {
    let text = "☀️ bright 界 👍🏽 e\u{301}";
    for width in 4..=20 {
        let plain = super::wrap_plain(text, width);
        assert!(plain.iter().all(|row| text_layout::width(row) <= width));
        assert!(
            super::wrap(text, width)
                .iter()
                .all(|row| row.width() <= width)
        );
        assert_eq!(plain.concat().replace(' ', ""), text.replace(' ', ""));
    }
}

#[test]
fn poi_arrows_hug_the_explored_cluster_with_boss_priority() {
    // A 10x10 canvas whose explored cluster occupies rows/cols 4..=5.
    let mut canvas = vec![vec![Tile::Empty; 10]; 10];
    canvas[4][4] = Tile::Room(1);
    canvas[5][5] = Tile::Room(2);

    let arrows = vec![
        // A tame arrow far away on the widget border...
        MapArrow {
            row: 0,
            col: 9,
            glyph: '\u{2197}',
            boss: false,
        },
        // ...and a boss arrow that clamps onto the same cluster-edge cell.
        MapArrow {
            row: 2,
            col: 9,
            glyph: '\u{2192}',
            boss: true,
        },
    ];
    let hugged = hug_poi_arrows(arrows, &canvas);

    // Both collapse onto the cluster's north-east corner cell (3, 6); the boss
    // outranks the tame arrow there.
    assert_eq!(hugged.len(), 1);
    assert_eq!((hugged[0].row, hugged[0].col), (3, 6));
    assert!(hugged[0].boss, "a boss arrow outranks a tame on one cell");

    // An empty canvas (nothing explored) leaves arrows untouched.
    let empty = vec![vec![Tile::Empty; 10]; 10];
    let kept = hug_poi_arrows(
        vec![MapArrow {
            row: 0,
            col: 9,
            glyph: '\u{2197}',
            boss: false,
        }],
        &empty,
    );
    assert_eq!((kept[0].row, kept[0].col), (0, 9));
}

// A fogged tracked room inside the explored cluster's box: the player stands
// at the west end of a long walked corridor and the room is a few cells east.
// Its arrow stays on the room's own cell. Pushed out to the box edge it would
// sit far past the room and still point east, sending the player beyond it.
#[test]
fn an_arrow_inside_the_explored_cluster_stays_on_its_target() {
    let mut canvas = vec![vec![Tile::Empty; 30]; 10];
    for (c, tile) in canvas[5].iter_mut().enumerate().take(21) {
        *tile = Tile::Room(c as u32);
    }
    canvas[4][0] = Tile::Room(100);

    let arrows = hug_poi_arrows(
        vec![MapArrow {
            row: 4,
            col: 3,
            glyph: '\u{2192}',
            boss: false,
        }],
        &canvas,
    );
    assert_eq!((arrows[0].row, arrows[0].col), (4, 3));
}

#[test]
fn rarity_color_uses_the_standard_rpg_palette() {
    assert_eq!(rarity_color("common"), Color::Rgb(0xff, 0xff, 0xff));
    assert_eq!(rarity_color("uncommon"), Color::Rgb(0x1e, 0xff, 0x00));
    assert_eq!(rarity_color("rare"), Color::Rgb(0x00, 0x70, 0xdd));
    assert_eq!(rarity_color("epic"), Color::Rgb(0xa3, 0x35, 0xee));
    assert_eq!(rarity_color("legendary"), Color::Rgb(0xff, 0x80, 0x00));
    // Anything unlabelled falls back to common white.
    assert_eq!(rarity_color("mystery"), Color::Rgb(0xff, 0xff, 0xff));
}
use ratatui::text::Line;

#[test]
fn scroll_offset_keeps_the_selection_visible_in_a_long_list() {
    // A 40-row list in a 10-tall window: the highlighted row must always land
    // inside the visible window [off, off+height) so nothing you're on scrolls
    // off-screen (the bug: titles/inventory ran off the bottom). Short lines,
    // so one logical line is one row.
    let lines: Vec<Line> = (0..40).map(|i| Line::from(format!("row {i}"))).collect();
    let (width, height) = (40usize, 10usize);
    let mut off = 0;
    for sel in 0..lines.len() {
        off = scroll_offset(off, &lines, Some(sel), width, height);
        assert!(
            sel >= off && sel < off + height,
            "row {sel} fell outside window [{off}, {})",
            off + height
        );
        assert!(off <= lines.len() - height, "offset never overscrolls");
    }
}

#[test]
fn wrapped_rows_matches_word_wrap() {
    assert_eq!(wrapped_rows("", 10), 1);
    assert_eq!(wrapped_rows("short", 10), 1);
    assert_eq!(wrapped_rows("exactly-10", 10), 1);
    // Two words that don't both fit wrap to a second row.
    assert_eq!(wrapped_rows("hello world", 8), 2);
    // A single word longer than the width breaks across rows (ceil 12/5).
    assert_eq!(wrapped_rows("abcdefghijkl", 5), 3);
    // A real crafting ingredient row wraps in the narrow side panel.
    let ing = "    cooking · 3 river trout, 2 wild sage, 1 salt block";
    assert!(wrapped_rows(ing, 28) >= 2, "long ingredient row must wrap");
}

#[test]
fn scroll_offset_reaches_the_end_when_rows_wrap() {
    // Each recipe is a short name line + a long ingredient line that wraps to
    // two rows in a narrow panel. The crafting bug: counting logical lines
    // (not wrapped rows) left the last recipes stranded below the screen.
    let (width, height) = (28usize, 12usize);
    let mut lines: Vec<Line> = Vec::new();
    let mut name_line = Vec::new();
    for i in 0..20 {
        name_line.push(lines.len());
        lines.push(Line::from(format!("> Recipe {i}")));
        lines.push(Line::from(format!(
            "    cooking · 3 river trout, 2 wild sage, 1 salt block ({i})"
        )));
    }
    let sel = *name_line.last().unwrap();
    let off = scroll_offset(0, &lines, Some(sel), width, height);
    // The selected line must sit inside the visible *rows*, not just lines.
    let rows: Vec<usize> = lines.iter().map(|l| line_rows(l, width)).collect();
    let win_top: usize = rows[..off].iter().sum();
    let sel_top: usize = rows[..sel].iter().sum();
    assert!(
        sel_top >= win_top && sel_top < win_top + height,
        "last recipe row {sel_top} outside visible rows [{win_top}, {})",
        win_top + height
    );
}

#[test]
fn compare_span_colours_upgrades_and_downgrades() {
    assert!(compare_span(None).is_none());
    assert!(compare_span(Some(18)).is_some(), "an upgrade shows a tag");
    assert!(compare_span(Some(-12)).is_some(), "a downgrade shows a tag");
}

#[test]
fn star_rating_fills_proportionally() {
    let stars = |v, m| {
        let spans = star_rating(v, m, Color::White);
        let filled = spans[0].content.chars().filter(|c| *c == '★').count();
        let empty = spans[1].content.chars().filter(|c| *c == '☆').count();
        (filled, empty)
    };
    assert_eq!(stars(0, 18), (0, 5));
    assert_eq!(stars(18, 18), (5, 0));
    assert_eq!(stars(9, 18), (3, 2)); // (9*5 + 9) / 18 = 3
    // Always exactly five stars, whatever the value.
    for v in 0..=18 {
        let (f, e) = stars(v, 18);
        assert_eq!(f + e, 5, "value {v}");
    }
}

#[test]
fn meter_fills_proportionally_and_clamps() {
    assert_eq!(meter(0, 100, 10), "░░░░░░░░░░");
    assert_eq!(meter(100, 100, 10), "██████████");
    assert_eq!(meter(50, 100, 10), "█████░░░░░");
    // Degenerate inputs never panic or overflow the width.
    assert_eq!(meter(5, 0, 6), "░░░░░░");
    assert_eq!(meter(999, 100, 6), "██████");
}

#[test]
fn fit_pads_short_names_and_ellipsizes_long_ones() {
    assert_eq!(text_layout::width(fit("Goblin", 10).as_str()), 10);
    assert_eq!(fit("Goblin", 10), "Goblin    ");
    let long = fit("Ancient Frost Wyrm", 8);
    assert_eq!(text_layout::width(long.as_str()), 8);
    assert!(long.ends_with('…'));
}

#[test]
fn equipped_inventory_tags_show_the_slot() {
    assert_eq!(inventory_item_tag(true, Some("weapon")), " [worn weapon]");
    assert_eq!(inventory_item_tag(true, Some("chest")), " [worn chest]");
    assert_eq!(inventory_item_tag(false, Some("ring")), " (ring)");
}

use super::super::svc::{LogKind, LogLine, empty_player_view};
use super::recent_log_tail;

fn line_text(line: &Line) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn log_view(entries: &[&str]) -> super::PlayerView {
    let mut view = empty_player_view();
    view.log = entries
        .iter()
        .map(|text| LogLine {
            text: (*text).to_string(),
            kind: LogKind::Normal,
        })
        .collect();
    view
}

#[test]
fn recent_log_reads_oldest_top_newest_bottom() {
    // view.log is chronological (oldest first). The feed must render the same
    // way: oldest at the top, newest resting on the bottom row, like any MUD
    // scrollback. This is the exact regression fix/mud-log-order corrects.
    let view = log_view(&["first", "second", "third"]);
    // Wide enough that nothing wraps, tall enough that all three fit.
    let rendered: Vec<String> = recent_log_tail(&view, 40, 8)
        .iter()
        .map(line_text)
        .collect();

    let index_of = |needle: &str| {
        rendered
            .iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{needle:?} missing from {rendered:?}"))
    };
    assert!(index_of("first") < index_of("second"));
    assert!(index_of("second") < index_of("third"));
    assert!(
        rendered.last().is_some_and(|line| line.contains("third")),
        "newest event must rest on the bottom row, got {rendered:?}"
    );
}

#[test]
fn recent_log_trims_oldest_when_it_overflows_height() {
    // Five events into a window that only fits two under the "Recent" header:
    // the two newest survive, in order, and the three oldest fall off the top.
    let view = log_view(&["e1", "e2", "e3", "e4", "e5"]);
    let rendered: Vec<String> = recent_log_tail(&view, 40, 3)
        .iter()
        .map(line_text)
        .collect();
    let joined = rendered.join("\n");

    for dropped in ["e1", "e2", "e3"] {
        assert!(
            !joined.contains(dropped),
            "oldest event {dropped:?} should have been trimmed, got {rendered:?}"
        );
    }
    assert!(joined.contains("e4") && joined.contains("e5"));
    assert!(
        rendered.last().is_some_and(|line| line.contains("e5")),
        "newest event must rest on the bottom row, got {rendered:?}"
    );
}

#[test]
fn the_xp_meter_stays_on_the_character_sheet_under_a_pile_of_titles() {
    // The bug: the right column of the full-screen character sheet listed
    // every earned title *before* Experience. Enough titles and the XP bar
    // walked off the bottom, a scroll away at best.
    let mut view = empty_player_view();
    view.level = 30;
    view.xp_into_level = 120;
    view.xp_for_next = 400;
    view.titles = (0..30).map(|i| format!("Champion of Zone {i}")).collect();

    let lines = super::sheet_derived(&view, ratatui::style::Color::White);
    let text: Vec<String> = lines.iter().map(line_text).collect();
    let xp_row = text
        .iter()
        .position(|l| l.contains("to next"))
        .expect("the sheet shows the xp meter");

    // The sheet only draws when the area is at least 18 rows tall, minus the
    // block border: the meter has to land inside that.
    assert!(
        xp_row < 16,
        "xp meter fell to row {xp_row}, off a 16-row column: {text:?}"
    );
    assert!(
        text.iter().any(|l| l.contains("+26 more")),
        "the title list is summarised rather than unbounded: {text:?}"
    );
}

#[test]
fn brackets_scroll_the_character_sheet_to_its_hidden_rows() {
    use ratatui::{Terminal, backend::TestBackend};

    // The sheet engages at 72x18, where the identity column (portrait,
    // vitals, purse) runs past the 16 rows inside the border. `[`/`]` shift
    // the shared offset; the sheet clamps it so the tallest column's last
    // row can reach the floor and no further.
    let mut view = empty_player_view();
    view.classed = true;
    view.level = 30;
    view.gold = 4242;
    view.banked_gold = 9000;
    let draw = |scroll: usize| {
        let mut terminal = Terminal::new(TestBackend::new(72, 18)).expect("terminal");
        let mut off = 0;
        terminal
            .draw(|frame| {
                off = super::draw_character_sheet(frame, frame.area(), &view, scroll);
            })
            .expect("draw");
        let buffer = terminal.backend().buffer();
        let text = (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        (off, text)
    };

    let (top, top_text) = draw(0);
    assert_eq!(top, 0);
    assert!(
        !top_text.contains("bank 9000"),
        "the purse starts below the fold:\n{top_text}"
    );

    let (bottom, bottom_text) = draw(usize::MAX);
    assert!(bottom > 0, "a sheet taller than the screen scrolls");
    assert!(
        bottom_text.contains("bank 9000"),
        "scrolled to the end, the last row is on screen:\n{bottom_text}"
    );
    assert_eq!(
        draw(bottom + 1).0,
        bottom,
        "the offset stops at the last row"
    );
}

// ---- combat action bar (mouse) --------------------------------------------

fn view_with_abilities(slots: &[u8]) -> super::PlayerView {
    use super::super::svc::AbilityView;
    let mut view = super::super::svc::empty_player_view();
    view.classed = true;
    view.abilities = slots
        .iter()
        .map(|&slot| AbilityView {
            slot,
            name: format!("Ability{slot}"),
            cost: 5,
            ready: true,
            effect: String::new(),
        })
        .collect();
    view
}

#[test]
fn action_bar_always_offers_attack_quaff_and_flee() {
    use super::super::state::ClickAction;
    let view = view_with_abilities(&[1, 2, 3]);
    let chips = super::combat_chips(&view, 80);
    let actions: Vec<ClickAction> = chips.iter().map(|c| c.action).collect();
    assert_eq!(
        actions.first(),
        Some(&ClickAction::Attack),
        "attack leads the bar"
    );
    // Quaff then Flee anchor the end - the two a wounded player reaches for.
    assert_eq!(actions[actions.len() - 2], ClickAction::Quaff);
    assert_eq!(actions[actions.len() - 1], ClickAction::Flee);
    assert!(
        actions.contains(&ClickAction::Ability(2)),
        "an ability slot in the middle is clickable"
    );
}

#[test]
fn action_bar_slot_ten_is_labelled_with_the_zero_key() {
    let view = view_with_abilities(&[10]);
    let chips = super::combat_chips(&view, 80);
    let slot_chip = chips
        .iter()
        .find(|c| c.action == super::super::state::ClickAction::Ability(10))
        .expect("slot 10 chip present");
    assert!(
        slot_chip.label.starts_with("0 "),
        "slot 10 casts with `0`, so its chip shows 0: {:?}",
        slot_chip.label
    );
}

#[test]
fn action_bar_drops_abilities_before_crowding_out_quaff_and_flee() {
    use super::super::state::ClickAction;
    // A narrow bar can't fit every ability, but Quaff and Flee must survive.
    let view = view_with_abilities(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let chips = super::combat_chips(&view, 24);
    let actions: Vec<ClickAction> = chips.iter().map(|c| c.action).collect();
    assert_eq!(actions.first(), Some(&ClickAction::Attack));
    assert!(
        actions.contains(&ClickAction::Quaff),
        "quaff kept on a narrow bar"
    );
    assert!(
        actions.contains(&ClickAction::Flee),
        "flee kept on a narrow bar"
    );
    let abilities = actions
        .iter()
        .filter(|a| matches!(a, ClickAction::Ability(_)))
        .count();
    assert!(
        abilities < 8,
        "some abilities are dropped when they don't fit"
    );
}

#[test]
fn room_panel_makes_each_foe_a_clickable_row() {
    use super::super::svc::{MobView, empty_player_view};
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let foe = |id: u32, name: &str, targeted: bool| MobView {
        id,
        name: name.to_string(),
        hp: 5,
        max_hp: 10,
        level: 3,
        rank: "common".to_string(),
        boss: false,
        targeted,
        school: "physical",
        weak: None,
        resist: None,
        dot_stacks: 0,
        stunned: false,
    };
    let mut view = empty_player_view();
    view.classed = true;
    view.mobs = vec![foe(11, "Goblin", false), foe(22, "Ogre", true)];

    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let panel = super::room_panel(&view, &usernames, 30, None);
    let (lines, hits) = (panel.body, panel.foe_hits);

    assert_eq!(hits.len(), 2, "one clickable row per foe");
    for (idx, id) in &hits {
        let want = if *id == 11 { "Goblin" } else { "Ogre" };
        assert!(
            line_text(&lines[*idx]).contains(want),
            "recorded row {idx} should be the {want} row"
        );
    }
    // The foe you're locked onto is flagged with » so a click's effect shows.
    let ogre_row = hits.iter().find(|(_, id)| *id == 22).unwrap().0;
    assert!(
        line_text(&lines[ogre_row]).contains('\u{00bb}'),
        "the targeted foe is marked with »"
    );
    // In the field layout the side panel swaps to the battle frame while a
    // foe is locked: the target's full nature and wide meter, the ability
    // roster with readiness, and the other foes still clickable for
    // switching the lock.
    use super::super::state::ClickAction;
    use super::super::svc::AbilityView;
    view.abilities = vec![
        AbilityView {
            slot: 1,
            name: "Cleave".to_string(),
            cost: 12,
            ready: true,
            effect: "heavy swing".to_string(),
        },
        AbilityView {
            slot: 2,
            name: "War Cry".to_string(),
            cost: 40,
            ready: false,
            effect: "a long empowering shout that would overflow the panel".to_string(),
        },
    ];
    // Stress the width budget: boss-sized HP numbers, a full traits line,
    // and afflictions all at once.
    view.mobs[1].hp = 12400;
    view.mobs[1].max_hp = 21000;
    view.mobs[1].weak = Some("frost");
    view.mobs[1].resist = Some("physical");
    view.mobs[1].dot_stacks = 2;
    view.mobs[1].stunned = true;
    let (blines, bhits) = super::battle_side_panel(&view, &usernames, 30);
    // The panel draws without terminal wrapping, so every line must be
    // pre-wrapped or sized to fit - an overflowing line just clips at the
    // border in the real UI.
    for l in &blines {
        let text = line_text(l);
        assert!(
            text_layout::width(text.as_str()) <= 30,
            "battle panel line overflows the panel: {text:?}"
        );
    }
    let all: String = blines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(all.contains("Battle"), "the battle section renders: {all}");
    assert!(
        all.contains("strikes with"),
        "the targeted foe shows its attack school: {all}"
    );
    assert!(all.contains("Ogre"), "the locked foe is named: {all}");
    assert!(
        all.contains("Also here") && all.contains("Goblin"),
        "the other foe stays visible for switching: {all}"
    );
    assert!(
        all.contains("Cleave") && all.contains("War Cry"),
        "the ability roster shows mid-fight: {all}"
    );
    let foe_hits = bhits
        .iter()
        .filter(|(_, a)| matches!(a, ClickAction::AttackMob(_)))
        .count();
    let cast_hits = bhits
        .iter()
        .filter(|(_, a)| matches!(a, ClickAction::Ability(_)))
        .count();
    assert_eq!(foe_hits, 2, "both foes stay clickable mid-fight");
    assert_eq!(cast_hits, 2, "each ability row casts on click");
}

#[test]
fn leaderboard_panel_shows_rank_level_class_and_value_per_board() {
    use super::super::svc::{LeaderboardEntry, LeaderboardView, empty_player_view};
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;
    use std::sync::Arc;

    let bob = uuid::Uuid::from_u128(1);
    let mut view = empty_player_view();
    view.classed = true;
    view.leaderboard = Arc::new(LeaderboardView {
        by_level: vec![LeaderboardEntry {
            user_id: bob,
            level: 42,
            class_key: "warrior".to_string(),
            value: 42,
        }],
        by_pvp_kills: vec![LeaderboardEntry {
            user_id: bob,
            level: 42,
            class_key: "warrior".to_string(),
            value: 7,
        }],
        by_gold: vec![LeaderboardEntry {
            user_id: bob,
            level: 42,
            class_key: "warrior".to_string(),
            value: 999,
        }],
    });

    let mut names: HashMap<uuid::Uuid, String> = HashMap::new();
    names.insert(bob, "Bob".to_string());
    let usernames = UsernameLookup::new(&names, None);
    let lines = super::leaderboard_panel(&view, &usernames);
    let joined = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");

    assert!(
        joined.contains("Bob"),
        "the resolved name is shown: {joined}"
    );
    assert!(joined.contains("Lv42"), "the level is shown: {joined}");
    assert!(
        joined.contains("WAR"),
        "the class abbreviation is shown: {joined}"
    );
    assert!(
        joined.contains("7 kills"),
        "the pvp kill count is shown: {joined}"
    );
    assert!(joined.contains("999g"), "the gold total is shown: {joined}");
}

#[test]
fn leaderboard_panel_handles_nobody_online_yet() {
    use super::super::svc::empty_player_view;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let mut view = empty_player_view();
    view.classed = true;
    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    // Must not panic on an empty leaderboard (the default `PlayerView`).
    let lines = super::leaderboard_panel(&view, &usernames);
    let joined = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(joined.contains("no one else is online yet"));
    assert!(joined.contains("no rivals slain yet"));
}

// The exits line says what is available; the heading line says which of them
// to take. That second question is the one the map itself cannot answer, since
// a zone boundary is a jump in the coordinate field rather than a direction.
#[test]
fn the_heading_line_names_the_exit_to_take_next() {
    use super::super::state::Heading;
    use super::super::svc::empty_player_view;
    use super::super::world::Dir;
    use super::super::worldmap::Route;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let mut view = empty_player_view();
    view.classed = true;
    view.exits = vec![
        (Dir::North, "north".to_string()),
        (Dir::Down, "down".to_string()),
    ];

    let panel = |heading| {
        let panel = super::room_panel(&view, &usernames, 40, heading);
        panel
            .body
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join("\n")
    };

    let toward = panel(Some(Heading::Toward(
        "the Vigil House",
        Route {
            next: Dir::Down,
            rooms: 4,
        },
    )));
    assert!(
        toward.contains("the Vigil House") && toward.contains("4 rooms"),
        "the heading names the place and how far it still is: {toward}"
    );
    assert!(
        toward.contains("take down"),
        "and names the very next exit, not just the destination: {toward}"
    );

    assert!(
        panel(Some(Heading::Arrived("the Vigil House"))).contains("you're here"),
        "arriving says so instead of pointing somewhere"
    );
    assert!(
        panel(Some(Heading::Unreachable("the Vigil House"))).contains("no way there"),
        "an unreachable mark admits it rather than showing a confident direction"
    );
    assert!(!panel(None).contains("heading"), "no mark, no line");
}

#[test]
fn foe_rows_carry_the_full_name_without_truncation() {
    use super::super::svc::{MobView, empty_player_view};
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let mut view = empty_player_view();
    view.classed = true;
    view.mobs = vec![MobView {
        id: 7,
        name: "a scrawny wolf-pup of the King's Road".to_string(),
        hp: 12,
        max_hp: 20,
        level: 2,
        rank: "common".to_string(),
        boss: false,
        targeted: false,
        school: "physical",
        weak: None,
        resist: None,
        dot_stacks: 0,
        stunned: false,
    }];
    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let panel = super::room_panel(&view, &usernames, 28, None);
    let all: String = panel
        .body
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !all.contains('\u{2026}'),
        "no ellipsis truncation in the foe roster: {all}"
    );
    // The whole name survives, wrapped across lines (whitespace collapses).
    let flat = all.replace('\n', " ");
    let squashed = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        squashed.contains("a scrawny wolf-pup of the King's Road"),
        "the full foe name is readable: {squashed}"
    );
    assert!(squashed.contains("12/20"), "the meter carries real numbers");
}

#[test]
fn battle_frame_names_the_foe_and_both_sides_vitals() {
    use super::super::svc::{MobView, empty_player_view};

    let mut view = empty_player_view();
    view.classed = true;
    view.hp = 156;
    view.max_hp = 210;
    view.resource = 40;
    view.max_resource = 100;
    view.resource_name = "Rage".to_string();
    view.shield = 24;
    view.mobs = vec![MobView {
        id: 9,
        name: "Vulcaranth, the Cinder-Wyrm".to_string(),
        hp: 1240,
        max_hp: 2100,
        level: 44,
        rank: "epic".to_string(),
        boss: true,
        targeted: true,
        school: "fire",
        weak: Some("frost"),
        resist: Some("fire"),
        dot_stacks: 2,
        stunned: false,
    }];
    let lines = super::battle_context(&view, 60).expect("a targeted foe raises the frame");
    let all: String = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(
        all.contains("Vulcaranth, the Cinder-Wyrm"),
        "full name: {all}"
    );
    assert!(all.contains("weak to frost"), "the tactical opening shows");
    assert!(all.contains("strikes with fire"), "the attack school shows");
    assert!(all.contains("1240/2100"), "the foe's real numbers show");
    assert!(all.contains("156/210"), "the player's vitals show");
    assert!(all.contains("40/100"), "the resource meter shows");
    assert!(all.contains("bleeding x2"), "afflictions show");
    assert!(all.contains("shield 24"), "player effects show");

    // No fight, no frame: the room prose keeps the column.
    view.mobs.clear();
    assert!(super::battle_context(&view, 60).is_none());
}

#[test]
fn journal_full_view_rows_wrap_and_carry_the_tracked_flag() {
    use super::super::svc::{QuestKind, QuestView, empty_player_view};

    let mut view = empty_player_view();
    view.classed = true;
    let q = QuestView {
        name: "Grave Relics".to_string(),
        desc: "The chapel will pay for three relics recovered from the depths \
               of the Sunken Catacombs, entered from Tasmania's square."
            .to_string(),
        done: false,
        reward: "150 gold".to_string(),
        kind: QuestKind::Board,
        target: Some(1),
    };
    let rows = super::quest_entry_rows(&q, &view, true, true, 30);
    let all: String = rows.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(all.contains("Grave Relics"), "the name renders: {all}");
    assert!(all.contains("tracked"), "the tracked flag renders: {all}");
    assert!(all.contains("150 gold"), "the reward renders: {all}");
    // The description is pre-wrapped: full-screen columns draw without
    // terminal wrapping, so an over-wide line would clip at the column edge.
    for r in &rows[1..] {
        let text = line_text(r);
        assert!(
            text_layout::width(text.as_str()) <= 30,
            "journal column line overflows: {text:?}"
        );
    }
}

#[test]
fn journal_seals_the_frontier_until_its_titles_are_held() {
    use super::super::svc::{QuestKind, QuestView, RoadStepView, empty_player_view};

    let mut view = empty_player_view();
    view.quests = vec![QuestView {
        name: "First Steps".to_string(),
        desc: "Leave the Hollow.".to_string(),
        done: false,
        reward: "25 gold + 20 xp".to_string(),
        kind: QuestKind::Starter,
        target: Some(1),
    }];
    view.road = vec![RoadStepView {
        boss: "the Elder Treant".to_string(),
        place: "Whisperwood",
        unlocks: "the descent into Duskhollow",
        done: false,
        current: true,
        target: Some(28),
    }];
    view.frontier_open = false;
    let (lines, _sel) = super::quests_panel(&view, 0, None);
    let all: String = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(
        all.contains("Enter track"),
        "the keys are named at the top of the panel: {all}"
    );
    assert!(all.contains("The Long Road"), "the roadmap section renders");
    assert!(all.contains("the Elder Treant"), "milestones are named");
    assert!(
        all.contains("The Frontier - sealed"),
        "a locked Frontier collapses to one line: {all}"
    );

    view.frontier_open = true;
    let (lines, _sel) = super::quests_panel(&view, 0, None);
    let all: String = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(
        !all.contains("The Frontier - sealed"),
        "an open Frontier drops the sealed line"
    );

    // Tracking: the tracked target's row carries the flag.
    let (lines, _sel) = super::quests_panel(&view, 0, Some(1));
    let all: String = lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
    assert!(all.contains("tracked"), "the tracked row is flagged: {all}");

    // The cursor continues past the quests onto the Long Road, so w/s can
    // walk (and scroll) the whole journal; a road row highlights and its
    // tracked lair carries the flag too.
    let (lines, sel) = super::quests_panel(&view, 1, Some(28));
    let sel = sel.expect("a road row can hold the cursor");
    assert!(
        line_text(&lines[sel]).contains("the Elder Treant"),
        "cursor row 1 is the first road milestone"
    );
    assert!(
        line_text(&lines[sel]).contains("tracked"),
        "a tracked crown is flagged"
    );
}

/// An atlas row for the land map, with only the fields that view reads set.
fn land(name: &'static str, explored: usize, chain: Option<(usize, usize)>) -> RegionProgress {
    RegionProgress {
        name,
        tier: "",
        note: "",
        total: 1000,
        explored,
        here: false,
        bosses: 9,
        levels: Some((90, 100)),
        chain,
    }
}

/// The whole atlas as a fresh-ish character sees it: a few lands walked, the
/// Frontier three zones deep and underfoot, everything else untouched.
fn sample_atlas() -> Vec<RegionProgress> {
    atlas_with(3)
}

/// The same atlas, but every chained land walked end to end, so every depth
/// counter carries its widest possible text.
fn walked_atlas() -> Vec<RegionProgress> {
    atlas_with(usize::MAX)
}

fn atlas_with(depth: usize) -> Vec<RegionProgress> {
    use crate::app::door::lateania::world::region_names;
    let chained = [
        ("The Frontier", 20usize),
        ("The Sundered Reaches", 20),
        ("Kaelmyr, the Ashen Reach", 20),
        ("The Sunderlakes", 14),
        ("Broceliande, the Greenwood", 20),
        ("Aelunor, the Faewood", 12),
        ("The Wildbound Waste", 3),
    ];
    let walked = [
        "The Frontier",
        "The Overworld & Capitals",
        "Embergate & the King's Road",
        "City Districts",
        "Wayfarer's Hollow",
    ];
    region_names()
        .into_iter()
        .map(|n| {
            let deep = depth == usize::MAX || walked.contains(&n);
            let mut r = land(
                n,
                if deep { 40 } else { 0 },
                chained
                    .iter()
                    .find(|(c, _)| *c == n)
                    .map(|&(_, z)| (if deep { depth.min(z) } else { 0 }, z)),
            );
            r.here = n == "The Frontier";
            r
        })
        .collect()
}

fn lines_of(atlas: &[RegionProgress]) -> Vec<String> {
    land_map_lines(atlas, 200)
        .into_iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

fn plain_lines() -> Vec<String> {
    lines_of(&sample_atlas())
}

#[test]
fn the_atlas_draws_every_road_in_the_world_and_invents_none() {
    use crate::app::door::lateania::worldmap::land_links;

    // The picture is hand-drawn, but which lands it joins is not: a road may
    // only be drawn where the room graph has one, and every road the room
    // graph has must be on the map. This is the test that fails when a new
    // country is wired into the world and nobody found it a place.
    let pair = |a: &'static str, b: &'static str| if a <= b { (a, b) } else { (b, a) };
    let mut drawn: Vec<(&str, &str)> = super::ROADS.iter().map(|r| pair(r.a, r.b)).collect();
    drawn.sort_unstable();
    let before = drawn.len();
    drawn.dedup();
    assert_eq!(before, drawn.len(), "a road is drawn twice");

    let mut real: Vec<(&str, &str)> = land_links()
        .iter()
        .flat_map(|(&here, theres)| theres.iter().map(move |&there| pair(here, there)))
        .collect();
    real.sort_unstable();
    real.dedup();
    assert_eq!(drawn, real);

    // And every land is somewhere: a keep, a name on a road, or called out as
    // reachable only by waystone. Exactly once, so none is drawn twice either.
    let mut placed: Vec<&str> = super::KEEPS
        .iter()
        .map(|k| k.region)
        .chain(super::PLACES.iter().map(|p| p.region))
        .chain(crate::app::door::lateania::worldmap::portal_lands())
        .collect();
    let before = placed.len();
    placed.sort_unstable();
    placed.dedup();
    assert_eq!(before, placed.len(), "a land is drawn twice");
    let mut names = crate::app::door::lateania::world::region_names();
    names.sort_unstable();
    assert_eq!(placed, names);
}

#[test]
fn the_atlas_lays_the_realm_out_the_way_it_is_walked() {
    let lines = plain_lines();
    let row = |needle: &str| {
        lines
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no row for {needle} in {lines:#?}"))
    };
    let col = |needle: &str| lines[row(needle)].find(needle).expect("column");

    // Two walled keeps side by side, with the road between them running from
    // one to the other, and the districts that open off both drawn between.
    assert!(col("OVERWORLD") < col("EMBERGATE"));
    assert_eq!(row("OVERWORLD"), row("EMBERGATE"));
    assert!(col("OVERWORLD") < col("City Districts"));
    assert!(col("City Districts") < col("EMBERGATE"));

    // The deep road runs south: the Reaches below the overworld, Kaelmyr below
    // the Reaches. Nothing on the map says why; that is the point.
    assert!(row("OVERWORLD") < row("Sundered Reaches"));
    assert!(row("Sundered Reaches") < row("Kaelmyr"));
    // The gentle countries sit north of the road, the dark ones south of it.
    for north in ["Aelunor", "Silvael", "Wildbound Waste", "Sunderlakes"] {
        assert!(row(north) < row("OVERWORLD"), "{north} belongs north");
    }
    for south in ["Sunken Catacombs", "Thornwood Hollows", "Drowned Caverns"] {
        assert!(row(south) > row("OVERWORLD"), "{south} belongs south");
    }
    // Aelunor is reached through Silvael, so it is drawn the far side of it.
    assert!(col("Aelunor") < col("Silvael"));

    // The lands no road reaches are named as such rather than drawn adrift.
    let ways = &lines[row("Only the Ways reach:")];
    assert!(ways.contains("Portal Villages"), "{ways}");
    assert!(ways.contains("Shattered Archipelago"), "{ways}");
}

#[test]
fn the_atlas_says_how_deep_you_have_walked_in_zones_not_rooms() {
    // Three zones into a twenty-zone country on 4% of its rooms: the map says
    // 3/20, because depth is what tells a player how far in they are. It says
    // nothing about bosses or levels even though the atlas rows carry both.
    let lines = plain_lines();
    assert!(
        lines.iter().any(|l| l.contains("Frontier  3/20")),
        "{lines:#?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("Kaelmyr  0/20")),
        "an unwalked land is named, not hidden: {lines:#?}"
    );
    // A land with no zone chain shows no depth at all.
    let districts = lines
        .iter()
        .find(|l| l.contains("City Districts"))
        .expect("districts");
    assert!(!districts.contains("City Districts  "), "{districts}");
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("20/1000") || l.contains("90")),
        "room counts and level bands belong to the text atlas: {lines:#?}"
    );
}

#[test]
fn the_land_map_stays_inside_the_narrowest_terminal_it_draws_into() {
    // `lands_fit` refuses to draw the map below 76 columns, so every row has to
    // fit that - with every depth counter at its widest, since the picture is
    // anchored on the roads and a name grows away from them as you explore.
    // This is the test that fails when a land is renamed to something too long.
    for atlas in [sample_atlas(), walked_atlas()] {
        for line in lines_of(&atlas) {
            assert!(
                line.chars().count() <= 76,
                "row overflows the 76-column floor: {line:?}"
            );
        }
    }
}

#[test]
fn no_land_on_the_atlas_is_written_over_by_another() {
    // Names and roads share one character grid, so a layout mistake shows up as
    // a name with a road punched through it. Every land has to survive whole,
    // at both ends of the exploration range.
    for atlas in [sample_atlas(), walked_atlas()] {
        let text = lines_of(&atlas).join("\n");
        for region in crate::app::door::lateania::world::region_names() {
            let name = land_chip_name(region);
            let name = match region == "The Overworld & Capitals"
                || region == "Embergate & the King's Road"
            {
                true => name.to_uppercase(),
                false => name,
            };
            assert!(text.contains(&name), "{name} is not readable on the map");
        }
        for depth in ["12/12", "3/3", "14/14", "20/20"] {
            assert!(
                !atlas.iter().any(|r| r
                    .chain
                    .is_some_and(|(w, z)| { format!("{w}/{z}") == depth }))
                    || text.contains(depth),
                "a depth counter was clipped: {depth}"
            );
        }
    }
}

#[test]
fn map_labels_drop_the_atlas_titles_tail_and_leading_the() {
    // The picture has to fit a terminal, so a label carries the short name.
    assert_eq!(land_chip_name("Kaelmyr, the Ashen Reach"), "Kaelmyr");
    assert_eq!(land_chip_name("Embergate & the King's Road"), "Embergate");
    assert_eq!(land_chip_name("The Overworld & Capitals"), "Overworld");
    assert_eq!(land_chip_name("Wayfarer's Hollow"), "Wayfarer's Hollow");
}

#[test]
fn the_land_map_only_offers_the_scroll_key_when_it_overflows() {
    // A hint for a key that does nothing is worse than no hint.
    let tall: String = land_map_lines(&sample_atlas(), 200)
        .last()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .unwrap_or_default();
    assert!(!tall.contains("scroll"), "{tall}");
    let short: String = land_map_lines(&sample_atlas(), 8)
        .last()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .unwrap_or_default();
    assert!(short.contains("[ ] scroll"), "{short}");
}

#[test]
fn every_class_glows_the_ability_that_drives_its_attack() {
    // The character sheet marks one attribute row as the class's key ability -
    // the score its damage leans on (`primary_score`). The mapping used to be a hand-kept
    // list of the first five classes, so a Berserker (STR) or a Bard (CHA) read
    // as if no attribute mattered to them at all.
    use crate::app::door::lateania::classes::Class;
    use ratatui::style::Modifier;

    for class in Class::ALL {
        let mut view = crate::app::door::lateania::svc::empty_player_view();
        view.classed = true;
        view.class_name = class.name().to_string();
        view.class_key = class.as_key().to_string();

        let labels: Vec<&str> = view.scores.rows().iter().map(|(l, _, _)| *l).collect();
        let glowing: Vec<String> = super::character_panel(&view)
            .iter()
            .filter_map(|line| {
                let label = line.spans.first()?;
                let name = label.content.trim().to_string();
                if !labels.contains(&name.as_str()) {
                    return None;
                }
                label
                    .style
                    .add_modifier
                    .contains(Modifier::BOLD)
                    .then_some(name)
            })
            .collect();

        assert_eq!(
            glowing,
            vec![class.primary_score().label().to_string()],
            "{} should glow exactly its key ability",
            class.name()
        );
    }
}

#[test]
fn every_class_wears_its_own_emblem_under_the_portrait() {
    // Same stale-list bug as the key ability: the portrait emblem was a
    // hand-kept map of ten class names, so the other seven callings stood under
    // a nameless "Adventurer" bust. Each class also gets its own glyph - two
    // callings sharing a mark makes the portrait say less than nothing.
    use crate::app::door::lateania::classes::Class;

    let mut seen: Vec<String> = Vec::new();
    for class in Class::ALL {
        let portrait =
            super::composed_portrait(class.as_key(), &[0u8; 4], ratatui::style::Color::White);
        let emblem = portrait.last().map(line_text).unwrap_or_default();
        assert!(
            emblem.contains(class.name()),
            "{} stands under \"{}\"",
            class.name(),
            emblem.trim()
        );
        let glyph = emblem.trim().chars().next().expect("an emblem glyph");
        assert!(
            !seen.contains(&glyph.to_string()),
            "{} reuses the {glyph} emblem",
            class.name()
        );
        seen.push(glyph.to_string());
    }
}

#[test]
fn every_attribute_rule_row_keeps_a_gap_before_the_rule() {
    use crate::app::door::lateania::stats::AbilityScores;
    let mut view = crate::app::door::lateania::svc::empty_player_view();
    view.level = 1;
    view.scores = AbilityScores {
        strength: 12,
        dexterity: 15,
        constitution: 10,
        intelligence: 7,
        wisdom: 17,
        charisma: 15,
    };
    let text: Vec<String> = super::attribute_rule_lines(&view)
        .iter()
        .map(line_text)
        .collect();
    for row in &text[1..] {
        assert!(row.contains("  each +1 modifier:"), "{row}");
    }
}

#[test]
fn the_creation_screen_states_what_every_score_does_in_numbers() {
    use crate::app::door::lateania::stats::AbilityScores;
    let mut view = crate::app::door::lateania::svc::empty_player_view();
    view.level = 1;
    view.scores = AbilityScores {
        strength: 16,
        dexterity: 8,
        constitution: 14,
        intelligence: 10,
        wisdom: 12,
        charisma: 6,
    };
    let text: Vec<String> = super::attribute_rule_lines(&view)
        .iter()
        .map(line_text)
        .collect();
    assert!(text[0].contains("a point to place every 4 levels, scores cap at 20"));
    let rows: Vec<&str> = text[1..].iter().map(|s| s.trim_end()).collect();
    assert_eq!(rows.len(), 6);
    assert!(
        rows[0].starts_with("  STR swings hit for +6%"),
        "{}",
        rows[0]
    );
    assert!(rows[0].ends_with("each +1 modifier: +2% swing damage"));
    assert!(
        rows[1].starts_with("  DEX 2% of swings glance for half"),
        "{}",
        rows[1]
    );
    assert!(
        rows[2].starts_with("  CON +8 max HP at level 1"),
        "{}",
        rows[2]
    );
    assert!(rows[3].starts_with("  INT spell power +0%"), "{}", rows[3]);
    assert!(
        rows[4].starts_with("  WIS +1 resource every tick"),
        "{}",
        rows[4]
    );
    assert!(
        rows[5].starts_with("  CHA shops 6% dearer, sells 6% cheaper, taming -6%"),
        "{}",
        rows[5]
    );
}

#[test]
fn the_point_screen_shows_now_and_after_for_every_score() {
    use crate::app::door::lateania::stats::ScoreOfferView;
    let mut view = crate::app::door::lateania::svc::empty_player_view();
    view.level = 8;
    view.score_points = 2;
    view.score_offer = vec![
        ScoreOfferView {
            label: "STR".to_string(),
            name: "Strength".to_string(),
            value: 13,
            modifier: 1,
            now: "swings hit for +2%".to_string(),
            after: Some("swings hit for +4%".to_string()),
            rule: "each +1 modifier: +2% swing damage".to_string(),
            hint: "hint".to_string(),
        },
        ScoreOfferView {
            label: "DEX".to_string(),
            name: "Dexterity".to_string(),
            value: 12,
            modifier: 1,
            now: "2% of swings crit for double".to_string(),
            after: Some("2% of swings crit for double".to_string()),
            rule: "rule".to_string(),
            hint: "hint".to_string(),
        },
        ScoreOfferView {
            label: "CON".to_string(),
            name: "Constitution".to_string(),
            value: 20,
            modifier: 5,
            now: "+40 max HP at level 8".to_string(),
            after: None,
            rule: "rule".to_string(),
            hint: "hint".to_string(),
        },
    ];
    let text: Vec<String> = super::score_point_lines(&view, 40)
        .iter()
        .map(line_text)
        .collect();
    assert!(
        text[1].contains("Level 8 - 2 attribute point(s) to place"),
        "{}",
        text[1]
    );
    assert_eq!(text[4], "  1 STR 13 (+1) · Strength");
    assert_eq!(text[5], "      now: swings hit for +2%");
    assert_eq!(text[6], "      +1 -> 14: swings hit for +4%");
    assert_eq!(text[7], "      each +1 modifier: +2% swing damage");
    assert_eq!(text[9], "  2 DEX 12 (+1) · Dexterity");
    assert_eq!(
        text[11],
        "      +1 -> 13: 2% of swings crit for double (the modifier moves at 14)"
    );
    assert_eq!(text[14], "  3 CON 20 (+5) · Constitution");
    assert_eq!(text[16], "      at the cap of 20");
}

/// The point screen blocks every key until the point is placed, so all six
/// choices must be on screen. The full layout is five rows a score, 34 in
/// all; on a standard 80x24 the game area has about 21, which used to leave
/// Wisdom and Charisma (keys 5 and 6) below the fold with no way to scroll.
/// When the rows run short every score collapses to one line.
#[test]
fn the_point_screen_fits_the_rows_it_has() {
    use crate::app::door::lateania::stats::{AbilityScores, Score, ScoreOfferView};
    let mut view = crate::app::door::lateania::svc::empty_player_view();
    view.level = 8;
    view.score_points = 1;
    let scores = AbilityScores {
        strength: 13,
        dexterity: 12,
        constitution: 20,
        intelligence: 10,
        wisdom: 9,
        charisma: 7,
    };
    view.score_offer = Score::ALL
        .iter()
        .map(|&which| {
            let value = scores.score(which);
            let mut raised = scores;
            let after = raised.raise(which).then(|| raised.effect(which, 8));
            ScoreOfferView {
                label: which.label().to_string(),
                name: which.name().to_string(),
                value,
                modifier: crate::app::door::lateania::stats::modifier(value),
                now: scores.effect(which, 8),
                after,
                rule: which.rule().to_string(),
                hint: which.hint().to_string(),
            }
        })
        .collect();

    let tall: Vec<String> = super::score_point_lines(&view, 40)
        .iter()
        .map(line_text)
        .collect();
    assert_eq!(tall.len(), 34, "the full layout when there is room");

    let short: Vec<String> = super::score_point_lines(&view, 21)
        .iter()
        .map(line_text)
        .collect();
    assert!(
        short.len() <= 21,
        "{} lines cannot fit 21 rows:\n{}",
        short.len(),
        short.join("\n")
    );
    let rows: Vec<&String> = short
        .iter()
        .filter(|l| l.trim_start().starts_with(char::is_numeric))
        .collect();
    assert_eq!(rows.len(), 6, "one line a score:\n{}", short.join("\n"));
    assert!(rows[0].starts_with("  1 STR 13 (+1)"), "{}", rows[0]);
    assert!(
        rows[0].contains("swings hit for +2% -> swings hit for +4%"),
        "{}",
        rows[0]
    );
    assert!(
        rows[1].contains("2% of swings crit for double -> the same until 14"),
        "{}",
        rows[1]
    );
    assert!(rows[2].contains("at the cap of 20"), "{}", rows[2]);
    assert!(
        rows[3].ends_with("· +2% spell power a mod, burst"),
        "the compact row still carries the rule in short: {}",
        rows[3]
    );
    assert!(rows[4].starts_with("  5 WIS 9 (-1)"), "{}", rows[4]);
    assert!(
        rows[4].ends_with("· +1 regen a mod, stamina"),
        "{}",
        rows[4]
    );
    assert!(rows[5].starts_with("  6 CHA 7 (-2)"), "{}", rows[5]);
    assert!(
        short.iter().any(|l| l.contains("1-6")),
        "the keys are still explained"
    );
}

#[test]
fn the_shop_screen_gives_each_item_one_line_and_stands_the_worn_piece_beside_it() {
    use crate::app::door::lateania::svc::{SectionRow, ShopEntryView, ShopView};
    use ratatui::{Terminal, backend::TestBackend};

    let entry = |name: &str, price: i64, pct: Option<i32>| ShopEntryView {
        item_id: 1,
        name: name.to_string(),
        rarity: "rare".to_string(),
        price,
        affordable: true,
        stats: "+16 atk".to_string(),
        compare: "vs worn: +8 atk".to_string(),
        compare_pct: pct,
        category: "Weapons",
        desc: "A two-handed brute that bites through mail."
            .to_string()
            .leak(),
        slot: Some("weapon".to_string()),
        worn_name: Some("Iron Longsword".to_string()),
        worn_stats: Some("+8 atk".to_string()),
    };
    let shop = ShopView {
        npc_name: "Bruna Ironhand".to_string(),
        shop_name: "The Ember Forge".to_string(),
        greeting: String::new(),
        entries: vec![
            entry("Steel Greatsword", 311, Some(6)),
            entry("Embergate Falchion", 873, Some(77)),
            entry("Rusty Shortsword", 25, Some(-73)),
        ],
    };
    let rows = vec![
        SectionRow::Header {
            key: "shop:Weapons".to_string(),
            label: "Weapons".to_string(),
            count: 3,
            collapsed: false,
        },
        SectionRow::Item { index: 0 },
        SectionRow::Item { index: 1 },
        SectionRow::Item { index: 2 },
    ];

    let mut terminal = Terminal::new(TestBackend::new(110, 24)).expect("terminal");
    terminal
        .draw(|frame| {
            super::draw_shop_screen(frame, frame.area(), &rows, &shop, 1, 477, 0);
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let text: Vec<String> = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();

    // Every listing is one row in the list column, not a wrapped stanza: the
    // three names and their header each sit on exactly one line there.
    let list: Vec<String> = text
        .iter()
        .map(|line| line.chars().take(57).collect())
        .collect();
    for name in [
        "Weapons",
        "Steel Greatsword",
        "Embergate Falchion",
        "Rusty Shortsword",
    ] {
        assert_eq!(
            list.iter().filter(|l| l.contains(name)).count(),
            1,
            "{name} should occupy exactly one line of the list:\n{}",
            text.join("\n")
        );
    }
    // Prices and upgrade tags survive the column edge rather than being clipped.
    assert!(
        list.iter()
            .any(|l| l.contains("873g") && l.contains("+77%")),
        "the price and the full upgrade tag should both fit:\n{}",
        text.join("\n")
    );
    // The selected piece stands next to what it would replace, on screen at once.
    let joined = text.join("\n");
    assert!(
        joined.contains("Iron Longsword") && joined.contains("instead of what you wear"),
        "the worn piece should be shown for comparison:\n{joined}"
    );
    assert!(
        joined.contains("Enter to buy"),
        "the buy prompt should name the price:\n{joined}"
    );
}

#[test]
fn the_shop_detail_still_ends_on_the_buy_prompt_at_the_smallest_full_screen() {
    use crate::app::door::lateania::svc::{SectionRow, ShopEntryView, ShopView};
    use ratatui::{Terminal, backend::TestBackend};

    // The full screen only engages at 100x20 (`draw` dispatches below that to
    // the rail), so the detail pane has to fit the worst case at exactly that
    // size: a piece with a slot, a worn rival, a delta, and the longest
    // description in the catalogue. The buy prompt is the last line, so if
    // anything is being clipped off the bottom it goes first.
    let shop = ShopView {
        npc_name: "Bruna Ironhand".to_string(),
        shop_name: "The Ember Forge".to_string(),
        greeting: String::new(),
        entries: vec![ShopEntryView {
            item_id: 1,
            name: "Embergate Falchion".to_string(),
            rarity: "rare".to_string(),
            price: 873,
            affordable: true,
            stats: "+16 atk  +4 arm  +30 hp".to_string(),
            compare: "vs worn: +8 atk  +2 arm".to_string(),
            compare_pct: Some(77),
            category: "Weapons",
            desc: "A chapel reliquary recovered from the old crypts below Tasmania."
                .to_string()
                .leak(),
            slot: Some("weapon".to_string()),
            worn_name: Some("Iron Longsword".to_string()),
            worn_stats: Some("+8 atk  +2 arm  +12 hp".to_string()),
        }],
    };
    let rows = vec![
        SectionRow::Header {
            key: "shop:Weapons".to_string(),
            label: "Weapons".to_string(),
            count: 1,
            collapsed: false,
        },
        SectionRow::Item { index: 0 },
    ];

    let mut terminal = Terminal::new(TestBackend::new(100, 20)).expect("terminal");
    terminal
        .draw(|frame| {
            super::draw_shop_screen(frame, frame.area(), &rows, &shop, 1, 477, 0);
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let text: Vec<String> = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();
    let joined = text.join("\n");
    assert!(
        joined.contains("Enter to buy"),
        "the detail pane must still reach its buy prompt at 100x20:\n{joined}"
    );
}

fn inv_row(name: &str, slot: Option<&str>, equipped: bool, pct: Option<i32>) -> InvView {
    InvView {
        item_id: 1,
        name: name.to_string(),
        rarity: "rare".to_string(),
        slot: slot.map(str::to_string),
        equipped,
        sell_price: 218,
        stats: "+16 atk  +4 arm  +30 hp".to_string(),
        compare: if equipped {
            String::new()
        } else {
            "vs worn: +8 atk  +2 arm".to_string()
        },
        compare_pct: pct,
        category: "Weapons",
        desc: "A chapel reliquary recovered from the old crypts below Tasmania.",
        worn_name: (!equipped).then(|| "Iron Longsword".to_string()),
        worn_stats: (!equipped).then(|| "+8 atk  +2 arm  +12 hp".to_string()),
    }
}

fn draw_inventory(
    width: u16,
    height: u16,
    inventory: &[InvView],
    cursor: usize,
    merchant_here: bool,
) -> Vec<String> {
    let mut view = empty_player_view();
    view.inventory = inventory.to_vec();
    view.gold = 477;
    view.shop = merchant_here.then(|| super::super::svc::ShopView {
        npc_name: "Bruna Ironhand".to_string(),
        shop_name: "The Ember Forge".to_string(),
        greeting: String::new(),
        entries: Vec::new(),
    });
    draw_inventory_view(width, height, &view, cursor)
}

fn draw_inventory_view(
    width: u16,
    height: u16,
    view: &super::PlayerView,
    cursor: usize,
) -> Vec<String> {
    use ratatui::{Terminal, backend::TestBackend};

    let inventory = &view.inventory;

    let rows: Vec<SectionRow> = std::iter::once(SectionRow::Header {
        key: "inv:Weapons".to_string(),
        label: "Weapons".to_string(),
        count: inventory.len(),
        collapsed: false,
    })
    .chain((0..inventory.len()).map(|index| SectionRow::Item { index }))
    .collect();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| {
            super::draw_inventory_screen(frame, frame.area(), &rows, view, cursor);
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn the_inventory_screen_gives_each_piece_one_line_and_stands_loot_against_the_worn_piece() {
    let inventory = vec![
        inv_row("Embergate Falchion", Some("weapon"), false, Some(77)),
        inv_row("Rusty Shortsword", Some("weapon"), false, Some(-73)),
        inv_row("Iron Longsword", Some("weapon"), true, None),
    ];
    let text = draw_inventory(110, 24, &inventory, 1, true);
    let joined = text.join("\n");

    // Each piece is one row of the list column, not a wrapped stanza.
    let list: Vec<String> = text
        .iter()
        .map(|line| line.chars().take(57).collect())
        .collect();
    for name in ["Embergate Falchion", "Rusty Shortsword"] {
        assert_eq!(
            list.iter().filter(|l| l.contains(name)).count(),
            1,
            "{name} should occupy exactly one line of the list:\n{joined}"
        );
    }
    // The upgrade tag and sell value fit, and worn gear is marked as worn.
    assert!(
        list.iter()
            .any(|l| l.contains("Embergate Falchion") && l.contains("218g") && l.contains("+77%")),
        "the sell value and the full upgrade tag should both fit:\n{joined}"
    );
    assert!(
        list.iter()
            .any(|l| l.contains("Iron Longsword") && l.trim_end().ends_with("worn")),
        "the worn piece should be tagged worn:\n{joined}"
    );
    // The selected loot stands against what it would replace, with its verbs.
    assert!(
        joined.contains("instead of what you wear"),
        "the worn piece should be shown for comparison:\n{joined}"
    );
    assert!(joined.contains("Enter to put it on"), "{joined}");
    assert!(joined.contains("x to sell - 218g"), "{joined}");
}

#[test]
fn the_inventory_screen_keeps_your_vitals_and_the_fight_in_sight() {
    // The pack covers the whole field, and it is the panel opened mid-fight
    // to drink something, so the header carries what the field would show.
    let mut view = empty_player_view();
    view.inventory = vec![inv_row("Iron Longsword", Some("weapon"), true, None)];
    view.hp = 37;
    view.max_hp = 210;
    view.resource_name = "Mana".to_string();
    view.resource = 12;
    view.max_resource = 80;
    let calm = draw_inventory_view(100, 20, &view, 1).join("\n");
    assert!(calm.contains("HP 37/210"), "{calm}");
    assert!(calm.contains("Mana 12/80"), "{calm}");
    assert!(!calm.contains("fighting"), "{calm}");

    view.in_combat_with = Some("Ash Wolf".to_string());
    let fighting = draw_inventory_view(100, 20, &view, 1).join("\n");
    assert!(fighting.contains("fighting Ash Wolf"), "{fighting}");
    // The prompts still fit under the extra header line at the smallest size.
    assert!(fighting.contains("Enter to take it off"), "{fighting}");
}

#[test]
fn the_inventory_detail_names_what_the_keys_do_to_worn_gear_at_the_smallest_full_screen() {
    // At exactly 100x20 (the smallest size `draw` sends here), the longest
    // description still leaves room for both prompts, which sit last.
    let loot = vec![inv_row(
        "Embergate Falchion",
        Some("weapon"),
        false,
        Some(77),
    )];
    let joined = draw_inventory(100, 20, &loot, 1, false).join("\n");
    assert!(joined.contains("Enter to put it on"), "{joined}");
    assert!(
        joined.contains("sells for 218g at a merchant"),
        "away from a shop the sell key is not offered as live:\n{joined}"
    );

    // Worn gear comes off with Enter and has to come off before it sells.
    let worn = vec![inv_row("Iron Longsword", Some("weapon"), true, None)];
    let joined = draw_inventory(100, 20, &worn, 1, true).join("\n");
    assert!(joined.contains("you are wearing this (weapon)"), "{joined}");
    assert!(joined.contains("Enter to take it off"), "{joined}");
    assert!(
        joined.contains("take it off before you sell it"),
        "{joined}"
    );
    assert!(
        !joined.contains("instead of what you wear"),
        "the worn piece is not compared against itself:\n{joined}"
    );
}

#[test]
fn the_side_rail_grows_with_the_terminal_but_stays_a_column() {
    use super::{SIDE_MAX, SIDE_NARROW, SIDE_WIDE, side_width};
    // A small terminal keeps the narrow rail it always had.
    assert_eq!(side_width(80), SIDE_NARROW);
    // At the old threshold nothing changes, so no one's layout shifts under them.
    assert_eq!(side_width(84), SIDE_WIDE);
    assert_eq!(side_width(136), SIDE_WIDE);
    // Past that it breathes: the reported 190-column terminal was spending a
    // third of the panel's height on wrap damage at a flat 34.
    assert_eq!(side_width(190), 47);
    // And it stops before the rail stops reading as a column.
    assert_eq!(side_width(400), SIDE_MAX);
    // Never wider than the screen it sits in.
    for w in [84u16, 100, 190, 400] {
        assert!(side_width(w) < w, "the rail must leave room for the world");
    }
}

#[test]
fn the_room_panel_pins_vitals_scrolls_the_rest_and_says_what_is_hidden() {
    use ratatui::text::Line;
    // A room panel shaped like the real one: vitals, a spacer, then more
    // content than the window can hold.
    let mut lines: Vec<Line<'static>> = vec![
        Line::from("Warrior lvl 9"),
        Line::from("HP 56/56"),
        Line::raw(""),
    ];
    for i in 0..20 {
        lines.push(Line::from(format!("row {i}")));
    }
    let (shown, pinned, off) = super::scroll_room_panel(lines.clone(), 0, 40, 10);
    assert_eq!(pinned, 3, "vitals and their spacer stay pinned");
    assert_eq!(off, 0);
    assert_eq!(shown.len(), 10, "the panel fills its window exactly");
    let text: Vec<String> = shown
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert_eq!(
        text[0], "Warrior lvl 9",
        "HP is never something you scroll to"
    );
    // 7 body rows fit alongside the marker, so 14 of the 20 are still below.
    assert!(
        text[9].contains("+14 more"),
        "the hidden count should be exact, got {:?}",
        text[9]
    );

    // Scrolled down, the pinned head stays put and the body moves under it.
    let (shown, pinned, off) = super::scroll_room_panel(lines.clone(), 5, 40, 10);
    assert_eq!((pinned, off), (3, 5));
    let text: Vec<String> = shown
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert_eq!(text[0], "Warrior lvl 9");
    assert_eq!(text[3], "row 5", "the body scrolled by the offset");

    // Scrolled to the end there is nothing hidden, so no marker claims there is.
    let (shown, _, off) = super::scroll_room_panel(lines.clone(), 999, 40, 10);
    let text: Vec<String> = shown
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(
        off > 0 && off < 20,
        "the offset clamps to the content: {off}"
    );
    assert!(
        !text.iter().any(|l| l.contains("more")),
        "no overflow marker at the end of the list: {text:?}"
    );
    assert!(
        text.iter().any(|l| l.contains("row 19")),
        "the last row is reachable: {text:?}"
    );

    // A panel that fits is left exactly as it was.
    let short = vec![
        Line::from("Warrior lvl 9"),
        Line::raw(""),
        Line::from("row 0"),
    ];
    let (shown, _, off) = super::scroll_room_panel(short.clone(), 0, 40, 10);
    assert_eq!((shown.len(), off), (3, 0));
}

#[test]
fn feeding_leads_the_panel_only_for_a_hurt_pet_and_otherwise_sits_under_it() {
    use super::super::svc::PetView;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let pet = |hp: i32, downed: bool| PetView {
        name: "Cave Bear".to_string(),
        glyph: "B".to_string(),
        level: 3,
        hp,
        max_hp: 180,
        attack: 20,
        downed,
        loyalty_pct: 45,
        meals_today: 2,
        feed_cost: 20,
        skills: Vec::new(),
    };
    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let render = |view: &crate::app::door::lateania::svc::PlayerView| {
        let panel = super::room_panel(view, &usernames, 28, None);
        panel.body.iter().map(line_text).collect::<Vec<_>>()
    };

    // A healthy pet: nothing urgent to do, so no action block, and the key sits
    // under the pet with what a meal buys. Every chip fits the narrowest rail.
    let mut view = empty_player_view();
    view.pet = Some(pet(180, false));
    assert!(super::room_actions(&view).is_empty());
    let lines = render(&view);
    let under = lines.join(" ");
    for chip in ["G feed 20g", "45% to Lv4", "2/4 today"] {
        assert!(under.contains(chip), "{chip} missing: {lines:#?}");
    }
    assert!(
        lines.iter().all(|l| text_layout::width(l.as_str()) <= 28),
        "{lines:#?}"
    );

    // Hurt or downed: `G` leads the panel, and is not repeated under the pet.
    for (hurt, label) in [
        (pet(90, false), "mend companion"),
        (pet(0, true), "rouse companion"),
    ] {
        let mut view = empty_player_view();
        view.pet = Some(hurt);
        let lines = render(&view);
        let joined = lines.join("\n");
        assert!(
            joined.contains("You can") && joined.contains(label),
            "{joined}"
        );
        assert_eq!(joined.matches("G ").count(), 1, "G shown once:\n{joined}");
        assert!(joined.contains("45% to Lv4"), "{joined}");
    }
}

#[test]
fn the_feed_key_is_only_offered_under_a_pet_a_meal_would_do_something_for() {
    use super::super::pets::{MEALS_PER_DAY, PET_MAX_LEVEL};
    use super::super::svc::PetView;

    let pet = |level: i32, meals_today: u32| PetView {
        name: "Cave Bear".to_string(),
        glyph: "B".to_string(),
        level,
        hp: 180,
        max_hp: 180,
        attack: 20,
        downed: false,
        loyalty_pct: 45,
        meals_today,
        feed_cost: 20,
        skills: Vec::new(),
    };
    let chips = |pet: &PetView| super::pet_feed_chips(pet).join(" ");

    assert!(chips(&pet(3, 2)).contains("G feed 20g"));
    // Healthy and out of meals: `G` would be turned away.
    let sated = chips(&pet(3, MEALS_PER_DAY));
    assert!(!sated.contains("G feed"), "{sated}");
    assert!(sated.contains("4/4 today"), "{sated}");
    // Healthy at the level cap: a meal has nothing left to raise.
    let capped = chips(&pet(PET_MAX_LEVEL, 0));
    assert_eq!(capped, "max level");
}

#[test]
fn what_this_room_offers_leads_the_panel_and_the_standing_keys_stay_short() {
    use super::super::svc::{ShopView, StableView};
    use super::{SIDE_MAX, SIDE_NARROW, SIDE_WIDE, footer_hints, room_actions};

    // A plain room with nothing to do in it offers no action block at all.
    let plain = empty_player_view();
    assert!(
        room_actions(&plain).is_empty(),
        "an empty field should not grow a 'You can' header"
    );

    // Standing at a merchant with a stable next door, both lead the panel, in
    // the loud style, under their own header.
    let mut town = empty_player_view();
    town.shop = Some(ShopView {
        npc_name: "Bruna Ironhand".to_string(),
        shop_name: "The Ember Forge".to_string(),
        greeting: String::new(),
        entries: Vec::new(),
    });
    town.stable = Some(StableView {
        kennel: Vec::new(),
        entries: Vec::new(),
    });
    let actions: Vec<String> = room_actions(&town)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(actions[0].contains("You can"), "got {actions:?}");
    assert!(
        actions[1].contains('b') && actions[1].contains("shop"),
        "got {actions:?}"
    );
    assert!(
        actions[2].contains('p') && actions[2].contains("stable"),
        "got {actions:?}"
    );

    // The standing keys that are the same in every room stay compact, and point
    // at the guide rather than reprinting it: the old block was eighteen lines
    // and pushed the panel off the bottom of the screen.
    // Nothing in the panel may run past the rail: it is painted pre-wrapped
    // into a fixed width with no wrapping, so an over-long line is simply
    // chopped at the edge ("f follow" came out as "f follo").
    for width in [
        SIDE_NARROW as usize,
        SIDE_WIDE as usize,
        47,
        SIDE_MAX as usize,
    ] {
        for line in room_actions(&town)
            .iter()
            .chain(footer_hints(&town, width).iter())
        {
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                text_layout::width(text.as_str()) <= width,
                "at width {width} this line is clipped: {text:?}"
            );
        }
    }
    let footer = footer_hints(&town, 47);
    assert!(
        footer.len() <= 8,
        "the standing-key block should stay short, got {} lines",
        footer.len()
    );
    let footer_text: String = footer
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(footer_text.contains("all keys"), "got {footer_text}");
    // The waypoint pair is a standing key: mark a spot, warp back to it later.
    assert!(footer_text.contains(": waypoint"), "got {footer_text}");
    assert!(footer_text.contains("/ warp"), "got {footer_text}");
    // `f follow` gave its place up to the waypoint and lives in the `?` guide.
    assert!(!footer_text.contains("f follow"), "got {footer_text}");

    // Once a waypoint is fixed, the warp chip names the zone it lands in - the
    // room panel no longer spends a standing line saying one is set. The zone
    // is world data of any length, so it is trimmed to the rail it is painted
    // into rather than chopped at the edge.
    let mut marked = town.clone();
    marked.waypoint = Some("The Verdant Highlands".to_string());
    assert!(
        footer_hints(&marked, SIDE_MAX as usize).iter().any(|l| l
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
            .contains("/ warp The Verdant Highlands")),
        "a wide rail should name the waypoint's zone in full"
    );
    for width in [SIDE_NARROW as usize, SIDE_WIDE as usize, SIDE_MAX as usize] {
        for line in footer_hints(&marked, width) {
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                text_layout::width(text.as_str()) <= width,
                "at width {width} the waypoint chip is clipped: {text:?}"
            );
        }
    }
    // Chat, ranks and leaving live in the `?` guide, not the standing block.
    for gone in ["' say", "! ranks", "Esc leave"] {
        assert!(
            !footer_text.contains(gone),
            "{gone:?} is back: {footer_text}"
        );
    }
    // The room-specific keys live up top now, not down here.
    assert!(
        !footer_text.contains("stable"),
        "'p stable' belongs in the action block: {footer_text}"
    );
}

#[test]
fn a_key_promoted_into_you_can_is_not_repeated_in_the_standing_keys() {
    use super::super::svc::FeatureView;
    use super::super::world::FeatureKind;
    use super::{footer_hints, room_action_entries, room_actions};

    // A room with something to look at: `o` is the key for it, and it is loud
    // in "You can" rather than a dim hint tucked inside the "Of note" list.
    let mut view = empty_player_view();
    view.features = vec![FeatureView {
        name: "a mossy well".to_string(),
        kind: FeatureKind::Scenery,
    }];
    let actions: String = room_actions(&view)
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        actions.contains("look / interact"),
        "looking is an action the room offers: {actions}"
    );

    // And having been promoted, it is gone from the dim block below: one key,
    // shown once, in the loud place.
    let footer: String = footer_hints(&view, 47)
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !footer.contains("o look"),
        "the standing keys should not echo a promoted key: {footer}"
    );
    // Keys that work everywhere are untouched by the promotion.
    assert!(footer.contains("wasd move"), "got {footer}");

    // Nothing to look at, nothing promoted, and the standing block keeps `o`.
    let bare = empty_player_view();
    assert!(room_action_entries(&bare).is_empty());
    let bare_footer: String = footer_hints(&bare, 47)
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(bare_footer.contains("o look"), "got {bare_footer}");
}

#[test]
fn the_standing_keys_are_pinned_to_the_floor_only_when_the_room_keeps_its_half() {
    use super::footer_anchor;
    // A tall rail: the block takes a fixed berth at the bottom, so the room's
    // state reads top-down and the keys stop floating wherever it ended.
    assert_eq!(footer_anchor(7, 40), Some(7));
    // Exactly half is still the room's to keep.
    assert_eq!(footer_anchor(7, 14), Some(7));
    // Below that, pinning would leave the room fewer rows than the key list,
    // so the block goes back to being ordinary scrolling content.
    assert_eq!(footer_anchor(7, 13), None);
    assert_eq!(footer_anchor(7, 8), None);
    // Nothing to pin (a fallen player's block is built, but an empty one is not).
    assert_eq!(footer_anchor(0, 40), None);
}

#[test]
fn the_stray_tutorial_gives_way_to_the_count_once_you_have_started_feeding() {
    use super::super::svc::WildlifeView;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let critter = |adoptable, streak| WildlifeView {
        name: "a scruffy stray dog".to_string(),
        note: String::new(),
        kind: String::new(),
        perk: String::new(),
        mythical: false,
        adoptable,
        adopt_streak: streak,
    };
    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let panel = |wildlife| {
        let mut view = empty_player_view();
        view.classed = true;
        view.wildlife = wildlife;
        // The rail wraps, so flatten to one whitespace-squashed string: the
        // assertions are about which words the panel says, not where it broke
        // them.
        let flat = super::room_panel(&view, &usernames, 34, None)
            .body
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join(" ");
        flat.split_whitespace().collect::<Vec<_>>().join(" ")
    };

    // First time: the mechanic is spelled out, because nothing else teaches it.
    let fresh = panel(vec![critter(true, None)]);
    assert!(
        fresh.contains("feed it daily"),
        "the first sight of an adoptable critter explains it: {fresh}"
    );

    // Once they have started, the sentence they already read gives way to the
    // count, which is shorter and tells them something they don't know.
    let courting = panel(vec![critter(true, Some((2, 5)))]);
    assert!(
        courting.contains("2/5 days"),
        "the progress replaces the lesson: {courting}"
    );
    assert!(
        !courting.contains("feed it daily"),
        "and does not print both: {courting}"
    );

    // A player who already keeps a stray can't court another, so the panel
    // stops offering a key that would do nothing.
    let done = panel(vec![critter(false, None)]);
    assert!(
        done.contains("a scruffy stray dog") && !done.contains("(~"),
        "no courting prompt once the slot is taken: {done}"
    );
}

#[test]
fn the_log_strip_grows_on_a_tall_terminal() {
    use super::log_strip_height;
    // A short terminal keeps what it had.
    assert_eq!(log_strip_height(24), 8);
    // The reported case: a tall window used to cap at 7 rows, so the events
    // scrolled away as fast as on a laptop.
    assert_eq!(log_strip_height(44), 12);
    assert_eq!(log_strip_height(80), 12, "capped, the field keeps the rest");
    // The field always keeps the larger share.
    for h in [24u16, 30, 44, 60, 80] {
        assert!(
            log_strip_height(h) < h / 2,
            "the log must not crowd out the world at height {h}"
        );
    }
}

// A target a floor away in the same land is not "too far": the journal says
// how many floors, and tracking it aims the map at the stair.
#[test]
fn quest_place_note_names_the_floor_of_a_target_in_the_same_land() {
    let mut view = empty_player_view();
    // The Sunken Citadel's Orrery Vault, one floor above the Archdemon's throne.
    view.room = Some(102);
    let note = super::quest_place_note(Some(110), &view).expect("the throne has a region");
    assert!(note.ends_with(" - 1 floor down"), "{note}");
    // The Frontier's first zone sits in its own reserved block.
    let note = super::quest_place_note(Some(2000), &view).expect("the frontier has a region");
    assert!(note.ends_with(" - beyond this land"), "{note}");
}

// ---- the tracked walk's stair on the world map ----------------------------

#[test]
fn the_tracked_stair_swaps_its_double_arrow_for_the_walks_single_arrow() {
    use crate::app::door::lateania::worldmap::{Climb, Coord, TrackAim};
    use ratatui::style::{Modifier, Style};
    use std::collections::HashMap;

    // Two rooms on one floor, each with a way down: the tracked walk leaves
    // by room 2's stair, room 3's is just another stair on the map. Every
    // stair is already drawn in the map's green, so the tracked one has to
    // read differently by glyph, not only by colour.
    let (cols, height) = (11, 7);
    let center = Coord { x: 0, y: 0, z: 0 };
    let coords: HashMap<_, _> = [
        (1, center),
        (2, Coord { x: 0, y: -1, z: 0 }),
        (3, Coord { x: -2, y: 0, z: 0 }),
    ]
    .into_iter()
    .collect();
    let stair = Style::default().fg(Color::Green);
    let tracked = Style::default()
        .fg(Color::Green)
        .add_modifier(Modifier::BOLD);
    let mut cells = vec![vec![(" ".to_string(), Style::default()); cols as usize]; height as usize];
    // The corner cell up and to the right of each stair room, as the canvas
    // places it: room 2 sits at (col 5, row 1), room 3 at (col 1, row 3).
    cells[0][6] = ("\u{21d3}".to_string(), stair);
    cells[2][2] = ("\u{21d3}".to_string(), stair);

    super::paint_track_aim(
        &mut cells,
        &coords,
        center,
        cols,
        height,
        Some(TrackAim::Stair {
            room: 2,
            climb: Climb::Down,
        }),
        1,
        tracked,
    );

    assert_eq!(
        cells[0][6],
        ("\u{2193}".to_string(), tracked),
        "the stair the walk takes shows the walk's own arrow in the tracked style"
    );
    assert_eq!(
        cells[2][2],
        ("\u{21d3}".to_string(), stair),
        "a stair not on the walk keeps its double arrow"
    );

    // The way up gets the up arrow.
    super::paint_track_aim(
        &mut cells,
        &coords,
        center,
        cols,
        height,
        Some(TrackAim::Stair {
            room: 3,
            climb: Climb::Up,
        }),
        1,
        tracked,
    );
    assert_eq!(cells[2][2], ("\u{2191}".to_string(), tracked));
}

// ---- The craft screen, and the map on a phone ---------------------------

fn craft_entry(
    name: &str,
    stats: &str,
    pct: Option<i32>,
    ingredients: Vec<(&str, u32, u32)>,
    skill_level: i32,
    level_req: i32,
) -> super::super::svc::CraftEntryView {
    use super::super::svc::{CraftEntryView, CraftIngredientView};
    let ingredients: Vec<CraftIngredientView> = ingredients
        .into_iter()
        .map(|(name, need, have)| CraftIngredientView {
            name: name.to_string(),
            need,
            have,
        })
        .collect();
    let short = ingredients.iter().any(|i| i.have < i.need);
    CraftEntryView {
        recipe: 0,
        item_id: 1,
        name: name.to_string(),
        rarity: "rare".to_string(),
        qty: 1,
        skill: "Smithing".to_string(),
        skill_level,
        level_req,
        xp: 70,
        inputs: ingredients
            .iter()
            .map(|i| format!("{}x {}", i.need, i.name))
            .collect::<Vec<_>>()
            .join(", "),
        ingredients,
        stats: stats.to_string(),
        compare: "vs worn: +8 atk".to_string(),
        compare_pct: pct,
        slot: Some("weapon".to_string()),
        worn_name: Some("Iron Longsword".to_string()),
        worn_stats: Some("+8 atk".to_string()),
        desc: "A blade folded from good steel.",
        category: "Weapons",
        held: None,
        craftable: skill_level >= level_req && !short,
        reason: String::new(),
    }
}

#[test]
fn the_craft_screen_counts_the_made_goods_already_in_the_pack() {
    let mut potion = craft_entry(
        "Healing Draught",
        "heals 60",
        None,
        vec![("Silverleaf", 2, 4)],
        12,
        8,
    );
    potion.slot = None;
    potion.category = "Heals";
    potion.held = Some(3);
    let mut ingot = craft_entry("Iron Ingot", "", None, vec![("Iron Ore", 2, 4)], 12, 8);
    ingot.slot = None;
    ingot.category = "Valuables";
    ingot.held = None;
    let text = draw_craft(110, 24, vec![potion, ingot], 1);

    let list: Vec<String> = text
        .iter()
        .map(|line| line.chars().take(57).collect())
        .collect();
    let potion_row = list
        .iter()
        .find(|l| l.contains("Healing Draught"))
        .expect("potion row");
    assert!(
        potion_row.contains("\u{00d7}3"),
        "a made good says how many are held: {potion_row}"
    );
    let ingot_row = list
        .iter()
        .find(|l| l.contains("Iron Ingot"))
        .expect("ingot row");
    assert!(
        !ingot_row.contains('\u{00d7}'),
        "a material carries no held count: {ingot_row}"
    );

    let detail: String = text
        .iter()
        .map(|line| line.chars().skip(57).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        detail.contains("3 in your pack"),
        "the detail pane says it too:\n{detail}"
    );
}

fn draw_craft(
    width: u16,
    height: u16,
    entries: Vec<super::super::svc::CraftEntryView>,
    cursor: usize,
) -> Vec<String> {
    use super::super::svc::CraftView;
    use ratatui::{Terminal, backend::TestBackend};

    let rows: Vec<SectionRow> = std::iter::once(SectionRow::Header {
        key: "craft:Smithing".to_string(),
        label: "Smithing".to_string(),
        count: entries.len(),
        collapsed: false,
    })
    .chain((0..entries.len()).map(|index| SectionRow::Item { index }))
    .collect();
    let craft = CraftView {
        stations: "forge".to_string(),
        entries,
    };
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| {
            super::draw_craft_screen(frame, frame.area(), &rows, &craft, cursor);
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn the_craft_screen_gives_each_recipe_one_line_and_says_what_it_makes() {
    let text = draw_craft(
        110,
        24,
        vec![
            craft_entry(
                "Steel Greatsword",
                "+16 atk",
                Some(6),
                vec![("Iron Ingot", 3, 5), ("Oak Plank", 1, 2)],
                12,
                8,
            ),
            craft_entry(
                "Mithril Greatsword",
                "+44 atk",
                Some(77),
                vec![("Mithril Ingot", 3, 1), ("Yew Plank", 1, 4)],
                12,
                8,
            ),
        ],
        // Row 0 is the Smithing header, so row 2 is the second recipe.
        2,
    );

    // Every recipe is one row in the list column, not a name-plus-wrapped-
    // ingredients stanza: the header and both names each sit on one line.
    let list: Vec<String> = text
        .iter()
        .map(|line| line.chars().take(57).collect())
        .collect();
    for name in ["Smithing (2)", "Steel Greatsword", "Mithril Greatsword"] {
        assert_eq!(
            list.iter().filter(|l| l.contains(name)).count(),
            1,
            "{name} should own exactly one list row in\n{}",
            list.join("\n")
        );
    }

    // The row says whether it can be made, and whether it beats what is worn -
    // the two things the sidebar panel never showed.
    let ready = list
        .iter()
        .find(|l| l.contains("Steel Greatsword"))
        .expect("steel row");
    assert!(ready.contains("ready"), "craftable row says so: {ready}");
    assert!(
        ready.contains("+6%"),
        "craftable row carries its tag: {ready}"
    );
    let short = list
        .iter()
        .find(|l| l.contains("Mithril Greatsword"))
        .expect("mithril row");
    assert!(
        short.contains("1/2"),
        "a row short of materials counts the lines it has covered: {short}"
    );

    // The detail pane names the material that is actually missing, with the
    // shortfall, instead of a bare "need materials".
    let detail: String = text
        .iter()
        .map(|line| line.chars().skip(57).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        detail.contains("Mithril Greatsword"),
        "detail names the highlighted recipe:\n{detail}"
    );
    assert!(
        detail.contains("+44 atk"),
        "detail says what it makes:\n{detail}"
    );
    assert!(
        detail.contains("Iron Longsword"),
        "detail stands it against what is worn:\n{detail}"
    );
    assert!(
        detail.contains("3x Mithril Ingot") && detail.contains("you have 1"),
        "detail names the short material and the shortfall:\n{detail}"
    );
    assert!(
        detail.contains("gather the missing materials"),
        "detail says what stands in the way:\n{detail}"
    );
}

#[test]
fn a_craft_gated_by_the_trade_says_the_level_not_the_materials() {
    let text = draw_craft(
        110,
        24,
        vec![craft_entry(
            "Mithril Greatsword",
            "+44 atk",
            Some(77),
            vec![("Mithril Ingot", 3, 9)],
            12,
            26,
        )],
        1,
    );
    let all = text.join("\n");
    assert!(
        all.contains("lvl 26"),
        "the list row names the gate:\n{all}"
    );
    assert!(
        all.contains("Smithing 26 first - you are 12"),
        "the prompt names the gate and where you stand:\n{all}"
    );
    assert!(
        !all.contains("gather the missing materials"),
        "materials are held, so that is not what blocks it:\n{all}"
    );
}

#[test]
fn the_map_sheds_its_legends_before_its_body_on_a_phone() {
    use super::{MapChrome, map_controls_line};
    use ratatui::layout::Rect;

    let rect = |w, h| Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };
    let chrome_rows = |c: &MapChrome| -> u16 {
        c.inspector
            + u16::from(c.controls)
            + u16::from(c.symbols)
            + u16::from(c.markers)
            + u16::from(c.terrain)
    };

    // A desktop terminal keeps everything it always had.
    let desktop = MapChrome::for_area(rect(120, 40));
    assert_eq!(chrome_rows(&desktop), 6, "full chrome on a big terminal");

    // A phone gets the crosshair and the controls and nothing else, so the map
    // body keeps the rows rather than spending them on legends that would be
    // clipped mid-word at this width anyway.
    let phone = MapChrome::for_area(rect(36, 18));
    assert_eq!(
        phone,
        MapChrome {
            inspector: 2,
            controls: true,
            symbols: false,
            markers: false,
            terrain: false,
        }
    );

    // The body never drops below a usable handful of rows: at the very floor,
    // header + chrome still leave more rows to the map than to the frame.
    let floor = rect(super::MAP_MIN_W, super::MAP_MIN_H);
    assert!(super::map_fits(floor), "the floor fits by definition");
    let body = floor.height - 1 - chrome_rows(&MapChrome::for_area(floor));
    assert!(
        body >= floor.height / 2,
        "the map keeps at least half the rows at the floor, got {body} of {}",
        floor.height
    );

    // And the control line shrinks to fit rather than being clipped: the keys
    // that close the map and mark a destination survive every width.
    for w in [32u16, 46, 64, 92, 140] {
        let line = map_controls_line(w);
        assert!(
            line.chars().count() <= w as usize,
            "controls fit {w} columns: {line:?}"
        );
        assert!(line.contains("m close") && line.contains("x mark"));
    }
}

#[test]
fn a_short_terminal_gives_the_field_its_rows_and_puts_the_events_in_the_rail() {
    // A phone held sideways is twenty rows; the full-width strip would take a
    // third of them off the one thing that cannot be scrolled back to.
    assert!(super::events_in_rail(20), "a short terminal uses the rail");
    assert!(
        !super::events_in_rail(40),
        "a tall terminal keeps the full-width strip"
    );
    // The rail's events block never eats the room summary above it.
    for h in [10u16, 16, 23] {
        let log = super::rail_log_height(h);
        assert!(log < h - log, "room summary keeps the larger share at {h}");
    }
}

/// Draw the narrow (phone) room layout into a `width` x `height` buffer and
/// return its rows as text plus the click rects it hands back.
fn draw_phone(
    view: &super::PlayerView,
    usernames: &crate::usernames::UsernameLookup<'_>,
    width: u16,
    height: u16,
) -> (
    Vec<String>,
    Vec<(ratatui::layout::Rect, super::super::state::ClickAction)>,
) {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    let mut hits = Vec::new();
    terminal
        .draw(|frame| hits = super::draw_narrow_field(frame, frame.area(), view, usernames))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let rows = (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    (rows, hits)
}

fn phone_foe(id: u32, name: &str, targeted: bool) -> super::super::svc::MobView {
    super::super::svc::MobView {
        id,
        name: name.to_string(),
        hp: 30,
        max_hp: 40,
        level: 7,
        rank: "common".to_string(),
        boss: false,
        targeted,
        school: "fire",
        weak: Some("frost"),
        resist: None,
        dot_stacks: 0,
        stunned: false,
    }
}

fn phone_abilities() -> Vec<super::super::svc::AbilityView> {
    [
        "Cleave",
        "Rend",
        "Shield Bash",
        "War Cry",
        "Whirlwind",
        "Last Stand",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| super::super::svc::AbilityView {
        slot: i as u8 + 1,
        name: name.to_string(),
        cost: 10,
        ready: true,
        effect: "hits hard".to_string(),
    })
    .collect()
}

#[test]
fn a_phone_gets_the_field_with_the_foes_and_room_keys_above_the_events() {
    use super::super::state::ClickAction;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let mut view = log_view(&["You arrive at the square.", "A crow calls overhead."]);
    view.room = Some(1);
    view.room_name = "Town Square".to_string();
    view.hp = 40;
    view.max_hp = 50;
    view.mobs = vec![phone_foe(11, "Goblin", false), phone_foe(22, "Ogre", false)];
    view.shop = Some(super::super::svc::ShopView {
        npc_name: "Bruna Ironhand".to_string(),
        shop_name: "The Ember Forge".to_string(),
        greeting: String::new(),
        entries: Vec::new(),
    });
    let names: HashMap<uuid::Uuid, String> = HashMap::new();
    let usernames = UsernameLookup::new(&names, None);
    let (width, height) = (44u16, 30u16);
    let (rows, hits) = draw_phone(&view, &usernames, width, height);
    let joined = rows.join("\n");

    assert!(
        rows[0].contains("40/50hp") && rows[0].trim_end().ends_with("= more"),
        "vitals and the rail chip on the top row:\n{joined}"
    );
    let log_h = super::narrow_log_height(height) as usize;
    let feed = rows[rows.len() - log_h..].join("\n");
    assert!(
        feed.contains("A crow calls overhead."),
        "the newest event sits in the feed under the field:\n{joined}"
    );
    let above_feed = &rows[rows.len() - log_h - 2..rows.len() - log_h];
    assert!(
        above_feed[0].contains("Goblin") && above_feed[0].contains("Ogre"),
        "the room's foes sit right above the feed:\n{joined}"
    );
    assert!(
        above_feed[1].contains("you can") && above_feed[1].contains("b shop here"),
        "what this room offers sits right above the feed:\n{joined}"
    );
    assert!(
        !joined.contains("unexplored"),
        "the field draws no colour key:\n{joined}"
    );

    // Every tap target lands on the text it names.
    let text_at = |r: &ratatui::layout::Rect| -> String {
        rows[r.y as usize]
            .chars()
            .skip(r.x as usize)
            .take(r.width as usize)
            .collect()
    };
    let rail = hits
        .iter()
        .find(|(_, a)| *a == ClickAction::ToggleRail)
        .expect("the rail chip is tappable");
    assert_eq!(text_at(&rail.0), "= more");
    for (id, name) in [(11, "Goblin"), (22, "Ogre")] {
        let foe = hits
            .iter()
            .find(|(_, a)| *a == ClickAction::AttackMob(id))
            .expect("each foe is tappable");
        assert!(
            text_at(&foe.0).contains(name),
            "the {name} tap target covers its name: {:?}",
            text_at(&foe.0)
        );
    }
}

#[test]
fn a_phone_mid_fight_trades_the_field_for_the_full_battle_frame() {
    use super::super::state::ClickAction;
    use super::super::svc::OccupantView;
    use crate::usernames::UsernameLookup;
    use std::collections::HashMap;

    let mut view = log_view(&["The Ogre swings at you."]);
    view.room = Some(1);
    view.class_name = "Warrior".to_string();
    view.hp = 40;
    view.max_hp = 50;
    view.abilities = phone_abilities();
    view.mobs = vec![phone_foe(11, "Goblin", false), phone_foe(22, "Ogre", true)];
    let rival = uuid::Uuid::from_u128(7);
    let names: HashMap<uuid::Uuid, String> = HashMap::from([(rival, "mat".to_string())]);
    let usernames = UsernameLookup::new(&names, None);

    // A phone held sideways is about 60x17 once the title and action bar are
    // off: the frame and the abilities sit side by side and all of it shows.
    let (rows, hits) = draw_phone(&view, &usernames, 60, 17);
    let joined = rows.join("\n");
    for want in ["HP", "Battle", "Ogre", "strikes with fire", "weak to frost"] {
        assert!(joined.contains(want), "{want:?} on screen:\n{joined}");
    }
    for a in &view.abilities {
        assert!(
            joined.contains(&a.name),
            "ability {:?} on screen:\n{joined}",
            a.name
        );
    }
    assert!(
        joined.contains("The Ogre swings at you."),
        "the fight's events still show:\n{joined}"
    );
    let casts = hits
        .iter()
        .filter(|(_, a)| matches!(a, ClickAction::Ability(_)))
        .count();
    assert_eq!(
        casts,
        view.abilities.len(),
        "every ability row casts on tap"
    );
    assert!(
        hits.iter().any(|(_, a)| *a == ClickAction::AttackMob(11)),
        "the other foe stays tappable to switch the lock"
    );

    // A duel reads the same way: the rival is named with their HP, where the
    // status bar used to know only mobs.
    view.mobs.clear();
    view.occupants = vec![OccupantView {
        user_id: rival,
        hp: 12,
        max_hp: 60,
        in_combat: true,
        alive: true,
        bio: String::new(),
        class_key: "rogue".to_string(),
        level: 9,
        appearance_idx: Vec::new(),
        attackable: true,
        targeted: true,
    }];
    let (rows, _) = draw_phone(&view, &usernames, 44, 30);
    let joined = rows.join("\n");
    assert!(
        joined.contains("Lv9 mat") && joined.contains("12/60"),
        "the duel rival and their HP show:\n{joined}"
    );
}
