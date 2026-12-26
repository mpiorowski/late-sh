use super::*;

const BOARD: HouseBoard = HouseBoard {
    game: FieldGame::Mural,
    moves_left: 10,
};

#[test]
fn the_house_board_leads_and_what_cannot_be_played_is_left_out() {
    let full = Offer {
        house_board: Some(BOARD),
        puzzle: Some(0),
    };
    assert_eq!(
        full.choices(),
        vec![
            Choice::HouseBoard(BOARD),
            Choice::Puzzle { difficulty: 0 },
            Choice::Dungeon,
            Choice::SayHi,
        ]
    );
    let between_boards = Offer {
        house_board: None,
        ..full
    };
    assert_eq!(
        Menu::new(between_boards).picked(),
        Choice::Puzzle { difficulty: 0 }
    );
    let nothing_to_solve = Offer {
        house_board: None,
        puzzle: None,
    };
    assert_eq!(
        nothing_to_solve.choices(),
        vec![Choice::Dungeon, Choice::SayHi]
    );
}

#[test]
fn the_cursor_stops_at_both_ends() {
    let mut menu = Menu::new(Offer {
        house_board: Some(BOARD),
        puzzle: Some(0),
    });
    menu.up();
    assert_eq!(menu.picked(), Choice::HouseBoard(BOARD));
    for _ in 0..9 {
        menu.down();
    }
    assert_eq!(menu.picked(), Choice::SayHi);
}
