//! The atlas' keys and clicks, as tables: a row is the keys, what they do to
//! the helm, and the words under the page for them, so a hint cannot name a
//! key that does something else. What the game has to do about a key comes
//! back as an [`Ask`]. The keys that are global on every page (the digits,
//! `?`, `m`, `+`, `-`, `v`, the backtick) are in none of the tables and come
//! back as [`Reply::Ignored`], except while a name is typed: then every key
//! is the name's.

use super::state::{Ask, CardName, Helm, MapKey, Mode, PackKey};
use super::ui::MapGrid;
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

struct Binding<K: 'static> {
    on: &'static [Press],
    does: K,
    hint: Option<(&'static str, &'static str)>,
}

const ENTER: &[Press] = &[Key(b'\r'), Key(b'\n')];
const ESC: u8 = 0x1B;
const BACK: &[Press] = &[Key(ESC), Key(b'q'), Key(b'Q')];
/// How far a capital or a shifted arrow goes.
const STRIDE: i32 = 5;

const fn go(on: &'static [Press], columns: i32, rows: i32) -> Binding<MapKey> {
    Binding {
        on,
        does: MapKey::Move { columns, rows },
        hint: None,
    }
}

const fn on<K>(
    on: &'static [Press],
    does: K,
    key: &'static str,
    words: &'static str,
) -> Binding<K> {
    Binding {
        on,
        does,
        hint: Some((key, words)),
    }
}

/// The hints fill the page of an 80 column terminal, which is why the arrows
/// have none.
const MAP: &[Binding<MapKey>] = &[
    go(&[Arrow(b'A'), Key(b'k')], 0, -1),
    go(&[Arrow(b'B'), Key(b'j')], 0, 1),
    go(&[Arrow(b'C'), Key(b'l')], 1, 0),
    go(&[Arrow(b'D'), Key(b'h')], -1, 0),
    go(&[ShiftArrow(b'A'), Key(b'K')], 0, -STRIDE),
    go(&[ShiftArrow(b'B'), Key(b'J')], 0, STRIDE),
    go(&[ShiftArrow(b'C'), Key(b'L')], STRIDE, 0),
    go(&[ShiftArrow(b'D'), Key(b'H')], -STRIDE, 0),
    on(&[Key(b'\t')], MapKey::PackFirst, "Tab", "pack"),
    Binding {
        on: &[BackTab],
        does: MapKey::PackLast,
        hint: None,
    },
    on(ENTER, MapKey::Launch, "Enter", "launch"),
    on(&[Key(b'o'), Key(b'O')], MapKey::OpenLanded, "o", "report"),
    on(&[Key(b'u'), Key(b'U')], MapKey::UpgradeShip, "u", "upgrade"),
    on(&[Key(b'b'), Key(b'B')], MapKey::StartOutpost, "b", "build"),
    on(&[Key(b's'), Key(b'S')], MapKey::GiveSalvage, "s", "give"),
    on(BACK, MapKey::Leave, "Esc", "leave"),
];

const PACK: &[Binding<PackKey>] = &[
    on(&[Arrow(b'A'), Key(b'k')], PackKey::Up, "↑↓", "gauge"),
    Binding {
        on: &[Arrow(b'B'), Key(b'j')],
        does: PackKey::Down,
        hint: None,
    },
    on(&[Arrow(b'C'), Key(b'l')], PackKey::Load, "←→", "points"),
    Binding {
        on: &[Arrow(b'D'), Key(b'h')],
        does: PackKey::Unload,
        hint: None,
    },
    on(&[Key(b'\t')], PackKey::Next, "Tab", "next"),
    Binding {
        on: &[BackTab],
        does: PackKey::Previous,
        hint: None,
    },
    on(ENTER, PackKey::Launch, "Enter", "launch"),
    on(BACK, PackKey::Back, "Esc", "map"),
];

/// A card with a name on it only closes.
const SHOWN: &[Binding<()>] = &[
    on(BACK, (), "Esc", "close"),
    Binding {
        on: ENTER,
        does: (),
        hint: None,
    },
];

/// The keys of a name being typed are every text field's
/// (`common/textarea_input.rs`); these are the two that end it.
const NAMING_HINTS: [(&str, &str); 2] = [("Enter", "keep the name"), ("Esc", "later")];

/// The hints for what is up: the card's while there is one, else the page's.
pub fn hints(helm: &Helm) -> Vec<(&'static str, &'static str)> {
    fn of<K>(table: &[Binding<K>]) -> Vec<(&'static str, &'static str)> {
        table.iter().filter_map(|binding| binding.hint).collect()
    }
    match &helm.mode {
        Mode::Map => of(MAP),
        Mode::Packing(_) => of(PACK),
        Mode::Card(card) => match &card.name {
            CardName::Kept(_) => of(SHOWN),
            CardName::Naming(_) => NAMING_HINTS.to_vec(),
        },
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
        Mode::Card(card) => {
            let at = card.at();
            match &mut card.name {
                CardName::Kept(_) => match find(SHOWN, event) {
                    Some(()) => {
                        helm.show_map();
                        Reply::Taken
                    }
                    None => Reply::Ignored,
                },
                CardName::Naming(naming) => {
                    match handle_single_line_edit(&mut naming.input, event, SUGGESTED_NAME_MAX) {
                        EditOutcome::Submit => Reply::Ask(naming.keep(at)),
                        EditOutcome::Cancel => {
                            helm.show_map();
                            Reply::Taken
                        }
                        // A key the field has no use for is not the page's
                        // either: Tab would leave the name half typed.
                        EditOutcome::Handled | EditOutcome::Ignored => Reply::Taken,
                    }
                }
            }
        }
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
        (Mode::Card(_), Some(_)) => Reply::Taken,
        (Mode::Map | Mode::Packing(_) | Mode::Card(_), None) => Reply::Ignored,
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
