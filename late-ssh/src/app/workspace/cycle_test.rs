use super::*;
use crate::app::door::spectate::state::SpectateGame;
use late_core::models::leaderboard::DailyPuzzle;

/// The stop after `current` over the legs as the cycle lists them.
fn next(
    my_turn_ids: &[Uuid],
    seated_tables: &[HouseTable],
    arcade_stops: &[DailyPuzzle],
    door_stops: &[Screen],
    watches: &[LiveGameKey],
    current: GameWorkspace,
) -> GameWorkspace {
    next_workspace(
        &stop_list(
            my_turn_ids,
            false,
            seated_tables,
            arcade_stops,
            door_stops,
            watches,
        ),
        current,
    )
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn from_home_enters_first_board() {
    assert_eq!(
        next(&[id(1), id(2)], &[], &[], &[], &[], GameWorkspace::Base),
        GameWorkspace::DailyBoard(id(1))
    );
}

#[test]
fn from_home_with_no_stops_stays_home() {
    assert_eq!(
        next(&[], &[], &[], &[], &[], GameWorkspace::Base),
        GameWorkspace::Base
    );
}

#[test]
fn advances_through_boards_then_wraps_home() {
    let ids = [id(1), id(2)];
    assert_eq!(
        next(&ids, &[], &[], &[], &[], GameWorkspace::DailyBoard(id(1))),
        GameWorkspace::DailyBoard(id(2))
    );
    assert_eq!(
        next(&ids, &[], &[], &[], &[], GameWorkspace::DailyBoard(id(2))),
        GameWorkspace::Base
    );
}

#[test]
fn board_no_longer_my_turn_restarts_from_front() {
    // Just moved on match 1: it left the my-turn list, so the next hop
    // goes to the front of what's still waiting.
    assert_eq!(
        next(
            &[id(2), id(3)],
            &[],
            &[],
            &[],
            &[],
            GameWorkspace::DailyBoard(id(1))
        ),
        GameWorkspace::DailyBoard(id(2))
    );
}

#[test]
fn last_board_gone_and_queue_empty_lands_home() {
    assert_eq!(
        next(&[], &[], &[], &[], &[], GameWorkspace::DailyBoard(id(1))),
        GameWorkspace::Base
    );
}

#[test]
fn seated_tables_slot_after_your_turn_boards() {
    let tables = [HouseTable::Poker, HouseTable::Tron];
    assert_eq!(
        next(
            &[id(1)],
            &tables,
            &[],
            &[],
            &[],
            GameWorkspace::DailyBoard(id(1))
        ),
        GameWorkspace::HouseTable(HouseTable::Poker)
    );
    assert_eq!(
        next(
            &[id(1)],
            &tables,
            &[],
            &[],
            &[],
            GameWorkspace::HouseTable(HouseTable::Poker)
        ),
        GameWorkspace::HouseTable(HouseTable::Tron)
    );
    assert_eq!(
        next(
            &[id(1)],
            &tables,
            &[],
            &[],
            &[],
            GameWorkspace::HouseTable(HouseTable::Tron)
        ),
        GameWorkspace::Base
    );
}

/// The minefield comes after the boards waiting on a move and before the
/// seats, while it holds opens for the player today.
#[test]
fn the_minefield_slots_between_your_turn_boards_and_the_tables() {
    let stops = stop_list(&[id(1)], true, &[HouseTable::Poker], &[], &[], &[]);
    assert_eq!(
        stops,
        [
            GameWorkspace::DailyBoard(id(1)),
            GameWorkspace::Field,
            GameWorkspace::HouseTable(HouseTable::Poker),
        ]
    );
    assert_eq!(
        next_workspace(&stops, GameWorkspace::DailyBoard(id(1))),
        GameWorkspace::Field
    );
    // Its opens spent, it is off the list, and the open board hops on from
    // the front like any stop that is gone.
    let stops = stop_list(&[id(1)], false, &[HouseTable::Poker], &[], &[], &[]);
    assert_eq!(
        next_workspace(&stops, GameWorkspace::Field),
        GameWorkspace::DailyBoard(id(1))
    );
}

#[test]
fn tables_only_cycle_works_without_boards() {
    let tables = [HouseTable::Blackjack];
    assert_eq!(
        next(&[], &tables, &[], &[], &[], GameWorkspace::Base),
        GameWorkspace::HouseTable(HouseTable::Blackjack)
    );
    assert_eq!(
        next(
            &[],
            &tables,
            &[],
            &[],
            &[],
            GameWorkspace::HouseTable(HouseTable::Blackjack)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn lost_seat_restarts_from_front() {
    assert_eq!(
        next(
            &[id(1)],
            &[HouseTable::Tron],
            &[],
            &[],
            &[],
            GameWorkspace::HouseTable(HouseTable::Poker)
        ),
        GameWorkspace::DailyBoard(id(1))
    );
}

#[test]
fn arcade_stops_slot_after_house_tables() {
    let tables = [HouseTable::Poker];
    let arcade = [DailyPuzzle::Sudoku, DailyPuzzle::Solitaire];
    assert_eq!(
        next(
            &[],
            &tables,
            &arcade,
            &[],
            &[],
            GameWorkspace::HouseTable(HouseTable::Poker)
        ),
        GameWorkspace::Arcade(DailyPuzzle::Sudoku)
    );
    assert_eq!(
        next(
            &[],
            &tables,
            &arcade,
            &[],
            &[],
            GameWorkspace::Arcade(DailyPuzzle::Sudoku)
        ),
        GameWorkspace::Arcade(DailyPuzzle::Solitaire)
    );
    assert_eq!(
        next(
            &[],
            &tables,
            &arcade,
            &[],
            &[],
            GameWorkspace::Arcade(DailyPuzzle::Solitaire)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn arcade_only_cycle_works_without_lobby_stops() {
    let arcade = [DailyPuzzle::LeWord];
    assert_eq!(
        next(&[], &[], &arcade, &[], &[], GameWorkspace::Base),
        GameWorkspace::Arcade(DailyPuzzle::LeWord)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &arcade,
            &[],
            &[],
            GameWorkspace::Arcade(DailyPuzzle::LeWord)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn live_doors_slot_last_then_wrap_home() {
    let arcade = [DailyPuzzle::Sudoku];
    let doors = [Screen::Dcss, Screen::Nethack];
    assert_eq!(
        next(
            &[],
            &[],
            &arcade,
            &doors,
            &[],
            GameWorkspace::Arcade(DailyPuzzle::Sudoku)
        ),
        GameWorkspace::Door(Screen::Dcss)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &arcade,
            &doors,
            &[],
            GameWorkspace::Door(Screen::Dcss)
        ),
        GameWorkspace::Door(Screen::Nethack)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &arcade,
            &doors,
            &[],
            GameWorkspace::Door(Screen::Nethack)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn door_only_cycle_hops_between_dungeons() {
    // Detaching from the only live dungeon goes straight home; with two, the
    // hop lands in the other one.
    let doors = [Screen::Nethack, Screen::Brogue];
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::Nethack)
        ),
        GameWorkspace::Door(Screen::Brogue)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &[Screen::Nethack],
            &[],
            GameWorkspace::Door(Screen::Nethack)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn recently_detached_lateania_leads_the_door_stops() {
    // Lateania sits first among the door stops (hub sidebar order), ahead of
    // the roguelikes, then the cycle wraps home.
    let doors = [Screen::Lateania, Screen::Dcss];
    assert_eq!(
        next(&[], &[], &[], &doors, &[], GameWorkspace::Base),
        GameWorkspace::Door(Screen::Lateania)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::Lateania)
        ),
        GameWorkspace::Door(Screen::Dcss)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::Dcss)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn native_remakes_slot_after_the_roguelikes() {
    // The roster order itself (Lateania, the roguelikes, then the two native
    // remakes) is pinned on `HubGame::ALL` by
    // `door/hub/state_test.rs::all_games_are_listed_in_order`; this list
    // mirrors it so the exercise here is the hop through it and the wrap
    // home off its tail.
    let doors = [Screen::Dcss, Screen::Darkroom, Screen::GreenDragon];
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::Dcss)
        ),
        GameWorkspace::Door(Screen::Darkroom)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::Darkroom)
        ),
        GameWorkspace::Door(Screen::GreenDragon)
    );
    assert_eq!(
        next(
            &[],
            &[],
            &[],
            &doors,
            &[],
            GameWorkspace::Door(Screen::GreenDragon)
        ),
        GameWorkspace::Base
    );
}

#[test]
fn ended_door_run_restarts_from_front() {
    // The dungeon run ended while detached: its stop left the list, so the
    // next hop drains the rest of the queue instead of bailing home.
    assert_eq!(
        next(
            &[id(1)],
            &[],
            &[],
            &[],
            &[],
            GameWorkspace::Door(Screen::Nethack)
        ),
        GameWorkspace::DailyBoard(id(1))
    );
}

#[test]
fn solved_arcade_stop_restarts_from_front() {
    // Just solved the sudoku: it left the unfinished list, so the next
    // hop goes back to the front of what's still waiting.
    assert_eq!(
        next(
            &[id(1)],
            &[],
            &[DailyPuzzle::Nonogram],
            &[],
            &[],
            GameWorkspace::Arcade(DailyPuzzle::Sudoku)
        ),
        GameWorkspace::DailyBoard(id(1))
    );
}

fn watch(game: SpectateGame, playname: &str) -> GameWorkspace {
    GameWorkspace::Watch(LiveGameKey::new(game, playname).expect("a handle"))
}

/// Every open watch is a stop after the doors, in the order handed in (the
/// caller's key order), and the last one goes home.
#[test]
fn open_watches_are_the_last_stops_before_home() {
    let doors = [Screen::Dcss];
    let watches = [
        LiveGameKey::new(SpectateGame::Dcss, "crawler").expect("a handle"),
        LiveGameKey::new(SpectateGame::Nethack, "digger").expect("a handle"),
    ];
    let hop = |current| next(&[], &[], &[], &doors, &watches, current);
    assert_eq!(
        hop(GameWorkspace::Door(Screen::Dcss)),
        watch(SpectateGame::Dcss, "crawler")
    );
    assert_eq!(
        hop(watch(SpectateGame::Dcss, "crawler")),
        watch(SpectateGame::Nethack, "digger")
    );
    assert_eq!(
        hop(watch(SpectateGame::Nethack, "digger")),
        GameWorkspace::Base
    );
    assert_eq!(
        next(&[], &[], &[], &[], &watches, GameWorkspace::Base),
        watch(SpectateGame::Dcss, "crawler")
    );
}
