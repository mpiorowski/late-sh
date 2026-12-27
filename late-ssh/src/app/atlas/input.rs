//! The atlas' keys and clicks, as tables: a row is the keys, what they do to
//! the helm, and the words under the page for them, so a hint cannot name a
//! key that does something else. What the game has to do about a key comes
//! back as an [`Ask`]. The keys that are global on every page (the digits,
//! `?`, `m`, `+`, `-`, `v`, the backtick) are in none of the tables and come
//! back as [`Reply::Ignored`], except while a name is typed: then every key
//! is the name's.

use super::state::{Ask, CardName, Deck, Helm, MapKey, Mode, PackKey, Stage, Turn};
use super::ui::{Hint, MapGrid, Stays};
use super::world::SUGGESTED_NAME_MAX;
use crate::app::common::textarea_input::{EditOutcome, handle_single_line_edit};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput};

/// What became of a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Not the atlas' key.
    Ignored,
    /// Taken, with nothing to ask of the game.
    Taken,
    Ask(Ask),
}

/// A key, whichever way the terminal sent it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Key(u8),
    Arrow(u8),
    ShiftArrow(u8),
    BackTab,
}

use Press::{Arrow, BackTab, Key, ShiftArrow};
use Stays::{Always, WithRoom};

struct Binding<K: 'static> {
    on: &'static [Press],
    does: K,
    hint: Option<Hint>,
}

const ENTER: &[Press] = &[Key(b'\r'), Key(b'\n')];
const ESC: u8 = 0x1B;
const BACK: &[Press] = &[Key(ESC), Key(b'q'), Key(b'Q')];
/// How far a capital or a shifted arrow goes.
const STRIDE: i32 = 5;

const fn quiet<K>(on: &'static [Press], does: K) -> Binding<K> {
    Binding {
        on,
        does,
        hint: None,
    }
}

const fn shown<K>(
    on: &'static [Press],
    does: K,
    key: &'static str,
    words: &'static str,
    stays: Stays,
) -> Binding<K> {
    Binding {
        on,
        does,
        hint: Some(Hint { key, words, stays }),
    }
}

const fn go(columns: i32, rows: i32) -> MapKey {
    MapKey::Move { columns, rows }
}

/// More than an 80 column terminal has room to hint at. The arrows are tried
/// without being told, so they go first; then what is asked for least often.
const MAP: &[Binding<MapKey>] = &[
    shown(
        &[Arrow(b'A'), Key(b'k')],
        go(0, -1),
        "arrows",
        "move",
        WithRoom(6),
    ),
    quiet(&[Arrow(b'B'), Key(b'j')], go(0, 1)),
    quiet(&[Arrow(b'C'), Key(b'l')], go(1, 0)),
    quiet(&[Arrow(b'D'), Key(b'h')], go(-1, 0)),
    quiet(&[ShiftArrow(b'A'), Key(b'K')], go(0, -STRIDE)),
    quiet(&[ShiftArrow(b'B'), Key(b'J')], go(0, STRIDE)),
    quiet(&[ShiftArrow(b'C'), Key(b'L')], go(STRIDE, 0)),
    quiet(&[ShiftArrow(b'D'), Key(b'H')], go(-STRIDE, 0)),
    shown(&[Key(b'\t')], MapKey::PackFirst, "Tab", "pack", WithRoom(1)),
    quiet(&[BackTab], MapKey::PackLast),
    shown(ENTER, MapKey::Launch, "Enter", "launch", Always),
    shown(
        &[Key(b'o'), Key(b'O')],
        MapKey::OpenLanded,
        "o",
        "report",
        Always,
    ),
    shown(
        &[Key(b'f'), Key(b'F')],
        MapKey::ShowFinds,
        "f",
        "finds",
        WithRoom(2),
    ),
    shown(
        &[Key(b'b'), Key(b'B')],
        MapKey::StartOutpost,
        "b",
        "build",
        WithRoom(3),
    ),
    shown(
        &[Key(b's'), Key(b'S')],
        MapKey::GiveSalvage,
        "s",
        "give",
        WithRoom(4),
    ),
    shown(
        &[Key(b'u'), Key(b'U')],
        MapKey::UpgradeShip,
        "u",
        "upgrade",
        WithRoom(5),
    ),
    shown(BACK, MapKey::Leave, "Esc", "leave", Always),
];

const PACK: &[Binding<PackKey>] = &[
    shown(
        &[Arrow(b'A'), Key(b'k')],
        PackKey::Up,
        "↑↓",
        "gauge",
        Always,
    ),
    quiet(&[Arrow(b'B'), Key(b'j')], PackKey::Down),
    shown(
        &[Arrow(b'C'), Key(b'l')],
        PackKey::Load,
        "←→",
        "points",
        Always,
    ),
    quiet(&[Arrow(b'D'), Key(b'h')], PackKey::Unload),
    shown(&[Key(b'\t')], PackKey::Next, "Tab", "next", Always),
    quiet(&[BackTab], PackKey::Previous),
    shown(ENTER, PackKey::Launch, "Enter", "launch", Always),
    // The panel says to press it whenever a report waits, packing or not.
    quiet(&[Key(b'o'), Key(b'O')], PackKey::OpenLanded),
    shown(BACK, PackKey::Back, "Esc", "map", Always),
];

/// From card to card, where more than one is up. These work while a name is
/// typed too, and leave what is typed on its card.
const TURN: &[Binding<Turn>] = &[
    shown(&[Key(b'\t')], Turn::Next, "Tab", "next", Always),
    quiet(&[BackTab], Turn::Previous),
];

/// The same from a card with nothing to type, where the arrows are free.
const TURN_ARROWS: &[Binding<Turn>] = &[
    quiet(&[Arrow(b'C'), Key(b'l')], Turn::Next),
    quiet(&[Arrow(b'D'), Key(b'h')], Turn::Previous),
];

const CLOSE: &[Binding<()>] = &[shown(BACK, (), "Esc", "close", Always), quiet(ENTER, ())];

/// A name that is sent has nothing to do but be left.
const CLOSE_SENT: &[Binding<()>] = &[shown(BACK, (), "Esc", "close", Always)];

/// The keys of a name being typed are every text field's
/// (`common/textarea_input.rs`); these are the two that end it.
const KEEP_HINT: Hint = Hint {
    key: "Enter",
    words: "keep it",
    stays: Always,
};
const LATER_HINT: Hint = Hint {
    key: "Esc",
    words: "later",
    stays: Always,
};

/// The hints for what is up: the card's while there is one, else the page's.
pub fn hints(helm: &Helm) -> Vec<Hint> {
    fn of<K>(table: &[Binding<K>]) -> Vec<Hint> {
        table.iter().filter_map(|binding| binding.hint).collect()
    }
    match &helm.mode {
        Mode::Map => of(MAP),
        Mode::Packing(_) => of(PACK),
        Mode::Cards(deck) => {
            let turn = match deck.several() {
                true => of(TURN),
                false => Vec::new(),
            };
            match &deck.open().name {
                CardName::Kept(_) | CardName::Unnamed => [turn, of(CLOSE)].concat(),
                CardName::Naming(naming) => match naming.stage {
                    Stage::Typing => [vec![KEEP_HINT], turn, vec![LATER_HINT]].concat(),
                    Stage::Sent(_) => of(CLOSE_SENT),
                },
            }
        }
    }
}

/// A key or a click. `grid` is where the map was last drawn.
pub fn handle_event(helm: &mut Helm, grid: Option<MapGrid>, event: &ParsedInput) -> Reply {
    if let ParsedInput::Mouse(mouse) = event {
        return handle_mouse(helm, grid, *mouse);
    }
    match &mut helm.mode {
        Mode::Map => match find(MAP, event) {
            Some(key) => reply(helm.press_map(key)),
            None => Reply::Ignored,
        },
        Mode::Packing(gauge) => {
            let gauge = *gauge;
            match find(PACK, event) {
                Some(key) => reply(helm.press_pack(gauge, key)),
                None => Reply::Ignored,
            }
        }
        Mode::Cards(deck) => match card_key(deck, event) {
            CardKey::Ignored => Reply::Ignored,
            CardKey::Taken => Reply::Taken,
            CardKey::Close => {
                helm.show_map();
                Reply::Taken
            }
            CardKey::Ask(ask) => Reply::Ask(ask),
        },
    }
}

/// What a key came to on the cards.
enum CardKey {
    Ignored,
    Taken,
    Close,
    Ask(Ask),
}

fn card_key(deck: &mut Deck, event: &ParsedInput) -> CardKey {
    let card = deck.open_mut();
    match &mut card.name {
        CardName::Kept(_) | CardName::Unnamed => {
            match (
                find(CLOSE, event),
                find(TURN, event).or(find(TURN_ARROWS, event)),
            ) {
                (Some(()), _) => CardKey::Close,
                (None, Some(turn)) => {
                    deck.turn(turn);
                    CardKey::Taken
                }
                (None, None) => CardKey::Ignored,
            }
        }
        CardName::Naming(naming) => match (&naming.stage, find(TURN, event)) {
            (Stage::Sent(_), _) => match find(CLOSE_SENT, event) {
                Some(()) => CardKey::Close,
                None => CardKey::Taken,
            },
            (Stage::Typing, Some(turn)) => {
                deck.turn(turn);
                CardKey::Taken
            }
            (Stage::Typing, None) => {
                let before = naming.input.clone();
                match handle_single_line_edit(&mut naming.input, event, SUGGESTED_NAME_MAX) {
                    EditOutcome::Submit => CardKey::Ask(naming.send(card.at)),
                    EditOutcome::Cancel => CardKey::Close,
                    // The field counts characters and the plate columns, so
                    // an edit can still be one too many.
                    EditOutcome::Handled => {
                        if !naming.fits() {
                            naming.input = before;
                        }
                        CardKey::Taken
                    }
                    // A key the field has no use for is not the page's
                    // either.
                    EditOutcome::Ignored => CardKey::Taken,
                }
            }
        },
    }
}

/// A lone Esc, which the root dispatches on its own and never as a key: the
/// card or the packing goes first, then the page.
pub fn handle_escape(helm: &mut Helm) -> Reply {
    handle_event(helm, None, &ParsedInput::Byte(ESC))
}

/// A left click puts the cursor on a sector, and leaves the packing where it
/// is. The terminal reports cells from 1, the grid counts from 0.
fn handle_mouse(helm: &mut Helm, grid: Option<MapGrid>, mouse: MouseEvent) -> Reply {
    let (MouseEventKind::Down, Some(MouseButton::Left)) = (mouse.kind, mouse.button) else {
        return Reply::Ignored;
    };
    let (Some(grid), Some(x), Some(y)) = (grid, mouse.x.checked_sub(1), mouse.y.checked_sub(1))
    else {
        return Reply::Ignored;
    };
    match (&helm.mode, grid.sector_at(x, y)) {
        (Mode::Map | Mode::Packing(_), Some(at)) => {
            helm.point_at(at);
            Reply::Taken
        }
        (Mode::Cards(_), Some(_)) => Reply::Taken,
        (Mode::Map | Mode::Packing(_) | Mode::Cards(_), None) => Reply::Ignored,
    }
}

fn reply(ask: Option<Ask>) -> Reply {
    match ask {
        Some(ask) => Reply::Ask(ask),
        None => Reply::Taken,
    }
}

fn find<K: Copy>(table: &[Binding<K>], event: &ParsedInput) -> Option<K> {
    let press = match event {
        ParsedInput::Byte(byte) => Key(*byte),
        ParsedInput::Char(ch) if ch.is_ascii() => Key(*ch as u8),
        ParsedInput::Arrow(key) => Arrow(*key),
        ParsedInput::ShiftArrow(key) => ShiftArrow(*key),
        ParsedInput::BackTab => BackTab,
        _ => return None,
    };
    table
        .iter()
        .find(|binding| binding.on.contains(&press))
        .map(|binding| binding.does)
}
