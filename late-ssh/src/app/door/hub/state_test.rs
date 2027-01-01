use late_core::models::reward::RewardTemplate;
use serde_json::json;
use uuid::Uuid;

use crate::app::door::hub::state::*;
use crate::app::games::chips::cooldown::{CooldownReward, CooldownTimers};

fn public() -> &'static [HubGame] {
    HubGame::roster(false, true)
}

/// The timers of an account no milestone has paid yet: one active `cooldown`
/// template per reward, and no claims.
fn open_timers() -> CooldownTimers {
    let templates: Vec<RewardTemplate> = CooldownReward::ALL
        .into_iter()
        .enumerate()
        .map(|(index, reward)| RewardTemplate {
            id: Uuid::now_v7(),
            key: reward.reward_key().to_string(),
            kind: "game_win".to_string(),
            params: json!({ "game": "game", "payout_kind": format!("kind-{index}") }),
            reward_chips: 10_000,
            claim_policy: "cooldown".to_string(),
            cooldown_seconds: Some(30 * 24 * 60 * 60),
        })
        .collect();
    CooldownTimers::from_rows(&templates, &[]).expect("a template per reward")
}

fn runner() -> &'static [HubGame] {
    HubGame::roster(true, true)
}

/// The rail is one loop: the cards, then the live rows, and back round.
#[test]
fn the_rail_wraps_through_the_cards_and_the_live_rows() {
    // Three cards, two live rows.
    let walk = |from: RailEntry, forward: bool| rail_step(3, 2, from, forward);
    assert_eq!(walk(RailEntry::Card(0), true), RailEntry::Card(1));
    assert_eq!(walk(RailEntry::Card(2), true), RailEntry::Live(0));
    assert_eq!(walk(RailEntry::Live(0), true), RailEntry::Live(1));
    assert_eq!(walk(RailEntry::Live(1), true), RailEntry::Card(0));

    // Up from the first card is the shortcut to the last live game.
    assert_eq!(walk(RailEntry::Card(0), false), RailEntry::Live(1));
    assert_eq!(walk(RailEntry::Live(0), false), RailEntry::Card(2));
}

/// With nobody playing the cards wrap among themselves.
#[test]
fn the_rail_wraps_the_cards_alone_when_nobody_is_live() {
    assert_eq!(
        rail_step(3, 0, RailEntry::Card(2), true),
        RailEntry::Card(0)
    );
    assert_eq!(
        rail_step(3, 0, RailEntry::Card(0), false),
        RailEntry::Card(2)
    );
}

#[test]
fn select_jumps_directly() {
    let mut s = State::default();
    s.select(public(), 11);
    assert_eq!(s.selected_game(public()), HubGame::GreenDragon);
    s.select(public(), 99);
    assert_eq!(s.selected_game(public()), HubGame::GreenDragon);
}

#[test]
fn all_games_are_listed_in_order() {
    assert_eq!(
        HubGame::ALL.map(HubGame::label),
        [
            "Night City",
            "Lateania",
            "Realm",
            "Atlas",
            "DCSS",
            "NetHack",
            "Brogue",
            "A Dark Room",
            "Zork Trilogy",
            "BashQuest",
            "Minecraft",
            "Vintage Story",
            "Green Dragon",
            "Usurper",
            "dopewars",
            "Rebels",
            "CodeKeep"
        ],
    );
}

/// Night City is a runner's card: first in the house for them, nowhere for
/// anyone else.
#[test]
fn night_city_heads_the_runner_roster_only() {
    assert_eq!(runner()[0], HubGame::NightCity);
    assert_eq!(&runner()[1..], public());
    assert!(!public().contains(&HubGame::NightCity));
    assert_eq!(HubGame::NightCity.group(), HubGroup::House);
    assert_eq!(State::default().selected_game(runner()), HubGame::NightCity);
}

/// With the atlas switched off its card is on nobody's hub, and nothing else
/// moves.
#[test]
fn the_atlas_is_on_the_hub_only_while_it_is_switched_on() {
    for is_runner in [true, false] {
        let on = HubGame::roster(is_runner, true);
        assert!(on.contains(&HubGame::Atlas));
        let rest: Vec<HubGame> = on
            .iter()
            .copied()
            .filter(|game| *game != HubGame::Atlas)
            .collect();
        assert_eq!(HubGame::roster(is_runner, false), rest);
    }
}

/// The selection is a game, not a row: joining #deadchannel puts Night
/// City above it without moving it, and leaving with Night City selected
/// falls back to the top of the roster that is left.
#[test]
fn selection_survives_the_roster_changing() {
    let mut s = State::default();
    s.select_game(runner(), HubGame::Nethack);
    assert_eq!(s.selected_game(public()), HubGame::Nethack);
    assert_eq!(s.selected_game(runner()), HubGame::Nethack);

    let mut s = State::default();
    s.select_game(runner(), HubGame::NightCity);
    assert_eq!(s.selected_game(runner()), HubGame::NightCity);
    assert_eq!(s.selected_game(public()), HubGame::Lateania);
}

/// The sidebar renders one header per group, so a group's games must sit
/// adjacent in `ALL`; an interleaved insertion would repeat its header.
#[test]
fn groups_are_contiguous_in_selector_order() {
    let groups: Vec<HubGroup> = HubGame::ALL.iter().map(|g| g.group()).collect();
    let mut seen: Vec<HubGroup> = Vec::new();
    for group in groups {
        match seen.last() {
            Some(last) if *last == group => {}
            _ => {
                assert!(
                    !seen.contains(&group),
                    "group {group:?} appears in two separate runs of HubGame::ALL"
                );
                seen.push(group);
            }
        }
    }
}

/// A landing scrolls only as far as the renderer last measured, and a newly
/// selected game starts at its top.
#[test]
fn scroll_clamps_to_the_measured_range_and_resets_on_switch() {
    let mut s = State::default();
    s.scroll_down();
    assert_eq!(s.scroll(), 0, "nothing measured yet, nothing to scroll");
    s.max_scroll().set(2);
    s.scroll_down();
    s.scroll_down();
    s.scroll_down();
    assert_eq!(s.scroll(), 2);
    s.scroll_up();
    assert_eq!(s.scroll(), 1);
    s.select(public(), 0);
    assert_eq!(s.scroll(), 1, "re-selecting the same game keeps the place");
    s.select(public(), 1);
    assert_eq!(s.scroll(), 0);
}

/// After a resize shortens the landing's range, the first press up moves the
/// page instead of spending presses on rows that no longer exist.
#[test]
fn scroll_up_after_the_range_shrinks_moves_at_once() {
    let mut s = State::default();
    s.max_scroll().set(10);
    for _ in 0..10 {
        s.scroll_down();
    }
    s.max_scroll().set(3);
    s.scroll_up();
    assert_eq!(s.scroll(), 2);
}

/// A refresh that fails takes down the timers already shown: a snapshot read
/// before a payout would go on saying "pays now" for a milestone that will
/// not pay again for a month. The landing falls back to its fixed line.
#[test]
fn a_failed_refresh_drops_the_timers_already_shown() {
    let mut s = State::default();
    s.request_timers()
        .send(open_timers())
        .expect("the state holds the receiver");
    assert!(s.tick(), "the first read lands");
    assert!(s.timers().is_some());

    // The read task ends without an answer: its sender is dropped.
    drop(s.request_timers());
    assert!(s.tick(), "the landing repaints without the stale timers");
    assert!(s.timers().is_none());
    assert!(!s.tick(), "nothing is in flight any more");
}
