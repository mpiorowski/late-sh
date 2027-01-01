//! The keys of the pages, as tables: a row is the keys, what they do, and
//! the words under the page for them, so a hint cannot name a key that does
//! something else. What the chart offers has its keys at the offers
//! (`chart::Act::key`), and the panel beside the chart is their hint.
//!
//! A letter means here what it means in a fight, or nothing there: `j` is a
//! jump on both. The keys that are global on every page (the digits, `?`,
//! `m`, `+`, `-`, `v`, the backtick) are in none of the tables and come back
//! as [`Reply::Ignored`], except while a name is typed: then every key is
//! the name's.

use super::cards::{self, Wants};
use super::chart;
use super::dock::Verb;
use super::house;
use super::scene::Scene;
use super::state::{About, Amount, Ask, Over, Pages, Tab, about, bench_things, choices, row_count};
use super::ui::{Drawn, Spot};
use super::words::Tone;
use crate::app::atlas::name::BadName;
use crate::app::atlas::ui::{Hint, Stays};
use crate::app::atlas::world::SUGGESTED_NAME_MAX;
use crate::app::common::textarea_input::{EditOutcome, handle_single_line_edit};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput};

/// What became of a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Not a key of the pages.
    Ignored,
    /// Taken, with nothing to ask of the game.
    Taken,
    Ask(Ask),
}

/// A key, whichever way the terminal sent it. Letters in lower case.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Key(u8),
    Arrow(u8),
    ShiftArrow(u8),
    BackTab,
    PageUp,
    PageDown,
}

use Press::{Arrow, BackTab, Key, PageDown, PageUp, ShiftArrow};
use Stays::{Always, WithRoom};

struct Binding<K: 'static> {
    on: &'static [Press],
    does: K,
    hint: Option<Hint>,
}

const ENTER: &[Press] = &[Key(b'\r'), Key(b'\n')];
const ESC: u8 = 0x1B;
const BACK: &[Press] = &[Key(ESC), Key(b'q')];
/// How far a shifted arrow goes on the chart.
const STRIDE: i32 = 5;
/// How far a whole page scrolls.
const PAGE: isize = 10;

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

/// On every page.
#[derive(Clone, Copy)]
enum PageKey {
    Next,
    Previous,
    Report,
    Back,
}

const PAGES: &[Binding<PageKey>] = &[
    shown(
        &[Key(b'\t')],
        PageKey::Next,
        "Tab",
        "next page",
        WithRoom(1),
    ),
    quiet(&[BackTab], PageKey::Previous),
    quiet(&[Key(b'o')], PageKey::Report),
    shown(BACK, PageKey::Back, "Esc", "back", Always),
];

/// Of a list at the dock.
#[derive(Clone, Copy)]
enum BenchKey {
    Up,
    Down,
    Do(Verb),
}

const BENCH: &[Binding<BenchKey>] = &[
    shown(&[Arrow(b'A')], BenchKey::Up, "↑↓", "pick", WithRoom(2)),
    quiet(&[Arrow(b'B')], BenchKey::Down),
    shown(ENTER, BenchKey::Do(Verb::Use), "Enter", "do it", Always),
    shown(
        &[Key(b'x')],
        BenchKey::Do(Verb::Shed),
        "x",
        "be rid of it",
        Always,
    ),
];

/// Of any other: the choices of an event, the house's affairs, the voices.
#[derive(Clone, Copy)]
enum ListKey {
    Up,
    Down,
    Use,
}

const EVENT: &[Binding<ListKey>] = &[
    shown(&[Arrow(b'A')], ListKey::Up, "↑↓", "pick", Always),
    quiet(&[Arrow(b'B')], ListKey::Down),
    shown(ENTER, ListKey::Use, "Enter", "do it", Always),
];

const HOUSE: &[Binding<ListKey>] = &[
    shown(&[Arrow(b'A')], ListKey::Up, "↑↓", "pick", WithRoom(2)),
    quiet(&[Arrow(b'B')], ListKey::Down),
    shown(ENTER, ListKey::Use, "Enter", "show on the chart", Always),
];

/// The rest of words that do not fit. Where there is more, its last line
/// names the key.
const READ: &[Binding<isize>] = &[quiet(&[PageUp], -1), quiet(&[PageDown], 1)];

/// Lines to scroll over.
const SCROLL: &[Binding<isize>] = &[
    shown(&[Arrow(b'A')], -1, "↑↓", "scroll", Always),
    quiet(&[Arrow(b'B')], 1),
    quiet(&[PageUp], -PAGE),
    quiet(&[PageDown], PAGE),
];

#[derive(Clone, Copy)]
enum ChartKey {
    Move {
        columns: i32,
        rows: i32,
    },
    Main,
    /// Back to the ship.
    Home,
}

const fn go(columns: i32, rows: i32) -> ChartKey {
    ChartKey::Move { columns, rows }
}

const CHART: &[Binding<ChartKey>] = &[
    shown(&[Arrow(b'A')], go(0, -1), "arrows", "look", Always),
    quiet(&[Arrow(b'B')], go(0, 1)),
    quiet(&[Arrow(b'C')], go(1, 0)),
    quiet(&[Arrow(b'D')], go(-1, 0)),
    quiet(&[ShiftArrow(b'A')], go(0, -STRIDE)),
    quiet(&[ShiftArrow(b'B')], go(0, STRIDE)),
    quiet(&[ShiftArrow(b'C')], go(STRIDE, 0)),
    quiet(&[ShiftArrow(b'D')], go(-STRIDE, 0)),
    shown(ENTER, ChartKey::Main, "Enter", "go", Always),
    shown(
        &[Key(b' ')],
        ChartKey::Home,
        "Space",
        "to the ship",
        WithRoom(2),
    ),
];

const SHEET: &[Binding<()>] = &[
    shown(ENTER, (), "Enter", "go on", Always),
    quiet(BACK, ()),
    quiet(&[Key(b' ')], ()),
];

/// The same with something of theirs to name.
const SHEET_NAME: &[Binding<bool>] = &[
    shown(ENTER, true, "Enter", "name it", Always),
    shown(BACK, false, "Esc", "later", Always),
];

const SURE: &[Binding<bool>] = &[
    shown(
        &[Key(b'y'), Key(b'\r'), Key(b'\n')],
        true,
        "Enter",
        "yes",
        Always,
    ),
    shown(
        &[Key(b'n'), Key(ESC), Key(b'q')],
        false,
        "Esc",
        "no",
        Always,
    ),
];

#[derive(Clone, Copy)]
enum AmountKey {
    By(i64),
    All,
    Pay,
    Back,
}

const AMOUNT: &[Binding<AmountKey>] = &[
    shown(&[Arrow(b'C')], AmountKey::By(1), "←→", "by 1", Always),
    quiet(&[Arrow(b'D')], AmountKey::By(-1)),
    shown(&[Arrow(b'A')], AmountKey::By(10), "↑↓", "by 10", Always),
    quiet(&[Arrow(b'B')], AmountKey::By(-10)),
    shown(&[Key(b'a')], AmountKey::All, "a", "all", WithRoom(1)),
    shown(ENTER, AmountKey::Pay, "Enter", "give", Always),
    shown(BACK, AmountKey::Back, "Esc", "no", Always),
];

/// Of a box with a list in it: the voices, a station's counter. `None`
/// leaves them be.
const LIST: &[Binding<Option<ListKey>>] = &[
    shown(&[Arrow(b'A')], Some(ListKey::Up), "↑↓", "pick", Always),
    quiet(&[Arrow(b'B')], Some(ListKey::Down)),
    shown(ENTER, Some(ListKey::Use), "Enter", "do it", Always),
    shown(BACK, None, "Esc", "not now", Always),
];

/// From card to card, where more than one is up. These work while a name is
/// typed too, and leave what is typed on its card.
const TURN: &[Binding<isize>] = &[
    shown(&[Key(b'\t')], 1, "Tab", "next", Always),
    quiet(&[BackTab], -1),
];

const TURN_ARROWS: &[Binding<isize>] = &[quiet(&[Arrow(b'C')], 1), quiet(&[Arrow(b'D')], -1)];

const CLOSE: &[Binding<()>] = &[shown(BACK, (), "Esc", "close", Always), quiet(ENTER, ())];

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

fn hints_of<K>(table: &[Binding<K>]) -> Vec<Hint> {
    table.iter().filter_map(|binding| binding.hint).collect()
}

/// The hint of a list's key says what it does to the row that is picked.
fn reworded(hints: Vec<Hint>, key: &str, words: Option<&'static str>) -> Vec<Hint> {
    hints
        .into_iter()
        .filter_map(|hint| match (hint.key == key, words) {
            (false, _) => Some(hint),
            (true, Some(words)) => Some(Hint { words, ..hint }),
            (true, None) => None,
        })
        .collect()
}

/// The keys of what is up: the box over the page while there is one, else
/// the page's.
pub(super) fn hints(pages: &Pages, scene: &Scene<'_>) -> Vec<Hint> {
    if let Some(over) = &pages.over {
        return match over {
            Over::Sheet(sheet) => match sheet.to_name {
                Some(_) => hints_of(SHEET_NAME),
                None => hints_of(SHEET),
            },
            Over::Sure(..) => hints_of(SURE),
            Over::Amount(..) => hints_of(AMOUNT),
            Over::Faces { .. } => reworded(hints_of(LIST), "Enter", Some("fight it")),
            Over::Counter { .. } => match scene.counter() {
                Some(_) => reworded(hints_of(LIST), "Enter", Some("buy it")),
                None => hints_of(CLOSE),
            },
            Over::Cards(deck) => {
                let turn = match deck.several() {
                    true => hints_of(TURN),
                    false => Vec::new(),
                };
                match deck.wants() {
                    Wants::Reading => [turn, hints_of(CLOSE)].concat(),
                    Wants::Typing => [vec![KEEP_HINT], turn, vec![LATER_HINT]].concat(),
                    Wants::Waiting => hints_of(CLOSE),
                }
            }
        };
    }
    let Some(tab) = pages.tab(scene) else {
        return Vec::new();
    };
    let own = match tab {
        Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew => {
            let things = bench_things(scene, tab);
            let picked = things.get(pages.row(tab, things.len()));
            let own = reworded(
                hints_of(BENCH),
                "Enter",
                picked.and_then(|thing| thing.verb()),
            );
            reworded(own, "x", picked.and_then(|thing| thing.shed()))
        }
        Tab::Event => hints_of(EVENT),
        Tab::House => hints_of(HOUSE),
        Tab::Chart => hints_of(CHART),
        Tab::Log | Tab::End => hints_of(SCROLL),
    };
    let mut all = own;
    if !scene.reports.is_empty() {
        all.push(Hint {
            key: "o",
            words: "report",
            stays: Always,
        });
    }
    all.extend(hints_of(PAGES));
    all
}

/// A key or a click. `drawn` is where everything last landed.
pub fn handle(pages: &mut Pages, scene: &Scene<'_>, drawn: &Drawn, event: &ParsedInput) -> Reply {
    if let ParsedInput::Mouse(mouse) = event {
        return handle_mouse(pages, scene, drawn, *mouse);
    }
    if let Some(why) = pages.out_of_date(scene) {
        pages.over = None;
        pages.say(Tone::Plain, why);
        return Reply::Taken;
    }
    match pages.over.take() {
        // Nothing gets past a box to the app, which would turn to another
        // screen on some keys. Only the guide opens over it.
        Some(over) => match (over_key(pages, scene, drawn, over, event), press(event)) {
            (Reply::Ignored, Some(press)) if press != Key(b'?') => Reply::Taken,
            (reply, _) => reply,
        },
        None => page_key(pages, scene, drawn, event),
    }
}

/// A lone Esc, which the root dispatches on its own and never as a key.
pub fn handle_escape(pages: &mut Pages, scene: &Scene<'_>) -> Reply {
    handle(pages, scene, &Drawn::default(), &ParsedInput::Byte(ESC))
}

fn reply(ask: Option<Ask>) -> Reply {
    match ask {
        Some(ask) => Reply::Ask(ask),
        None => Reply::Taken,
    }
}

fn page_key(pages: &mut Pages, scene: &Scene<'_>, drawn: &Drawn, event: &ParsedInput) -> Reply {
    let (Some(tab), Some(press)) = (pages.tab(scene), press(event)) else {
        return Reply::Ignored;
    };
    let reply = match find(PAGES, press) {
        Some(key) => {
            pages.notice = None;
            return page_wide(pages, scene, tab, key);
        }
        None => own_key(pages, scene, tab, press),
    };
    match (reply, find(READ, press)) {
        (Some(reply), _) => reply,
        (None, Some(by)) => {
            pages.read_on(about(pages, scene, tab), drawn.reach, by);
            Reply::Taken
        }
        (None, None) => Reply::Ignored,
    }
}

fn page_wide(pages: &mut Pages, scene: &Scene<'_>, tab: Tab, key: PageKey) -> Reply {
    match key {
        PageKey::Next => pages.turn(scene, 1),
        PageKey::Previous => pages.turn(scene, -1),
        PageKey::Report => return reply(pages.read_report(scene)),
        PageKey::Back => match super::state::tabs(scene).first() {
            Some(first) if *first != tab => pages.open(scene, *first),
            Some(_) | None => return Reply::Ask(Ask::Leave),
        },
    }
    Reply::Taken
}

/// A key of the page that is on. `None` when it has no use for it.
fn own_key(pages: &mut Pages, scene: &Scene<'_>, tab: Tab, press: Press) -> Option<Reply> {
    let total = row_count(scene, tab);
    let said = pages.notice.take();
    let ask = match tab {
        Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew => {
            let Some(key) = find(BENCH, press) else {
                pages.notice = said;
                return None;
            };
            let verb = match key {
                BenchKey::Up => {
                    pages.step_row(tab, total, -1);
                    None
                }
                BenchKey::Down => {
                    pages.step_row(tab, total, 1);
                    None
                }
                BenchKey::Do(verb) => Some(verb),
            };
            let things = bench_things(scene, tab);
            match (verb, things.get(pages.row(tab, total))) {
                (Some(verb), Some(thing)) => pages.use_thing(scene, thing, verb),
                (Some(_), None) | (None, _) => None,
            }
        }
        Tab::Event => {
            let Some(key) = find(EVENT, press) else {
                pages.notice = said;
                return None;
            };
            let last = choices(scene).len().saturating_sub(1);
            let row = pages.choice(scene);
            match key {
                ListKey::Up => {
                    pages.pick_choice(scene, row.map_or(0, |row| row.saturating_sub(1)));
                    None
                }
                ListKey::Down => {
                    pages.pick_choice(scene, row.map_or(0, |row| (row + 1).min(last)));
                    None
                }
                ListKey::Use => pages.choose(scene),
            }
        }
        Tab::House => {
            let Some(key) = find(HOUSE, press) else {
                pages.notice = said;
                return None;
            };
            match key {
                ListKey::Up => pages.step_row(tab, total, -1),
                ListKey::Down => pages.step_row(tab, total, 1),
                ListKey::Use => {
                    if let Some(affair) = house::affairs(scene).get(pages.row(tab, total)) {
                        pages.show_on_chart(scene, affair.at());
                    }
                }
            }
            None
        }
        Tab::Log | Tab::End => {
            let Some(by) = find(SCROLL, press) else {
                pages.notice = said;
                return None;
            };
            pages.step_row(tab, total, by);
            None
        }
        Tab::Chart => match (find(CHART, press), press) {
            (Some(ChartKey::Move { columns, rows }), _) => {
                pages.move_cursor(scene, columns, rows);
                None
            }
            (Some(ChartKey::Main), _) => pages.press_main(scene),
            (Some(ChartKey::Home), _) => {
                pages.look_at(scene, scene.at());
                None
            }
            (None, Key(key)) if is_act(key) => pages.press_act(scene, char::from(key)),
            (None, _) => {
                pages.notice = said;
                return None;
            }
        },
    };
    Some(reply(ask))
}

fn is_act(key: u8) -> bool {
    chart::ACTS
        .into_iter()
        .any(|act| act.key() == char::from(key))
}

/// What a key does to a box with a list in it.
enum Picking {
    To(usize),
    Use,
    Close,
    Nothing,
}

fn picking(press: Option<Press>, row: usize, total: usize) -> Picking {
    match press.and_then(|press| find(LIST, press)) {
        Some(Some(ListKey::Up)) => Picking::To(row.saturating_sub(1)),
        Some(Some(ListKey::Down)) => Picking::To((row + 1).min(total.saturating_sub(1))),
        Some(Some(ListKey::Use)) => Picking::Use,
        Some(None) => Picking::Close,
        None => Picking::Nothing,
    }
}

/// A key while something is up over the page. `Ignored` is one that does
/// nothing to it.
fn over_key(
    pages: &mut Pages,
    scene: &Scene<'_>,
    drawn: &Drawn,
    over: Over,
    event: &ParsedInput,
) -> Reply {
    let press = press(event);
    let (over, reply) = match over {
        Over::Sheet(sheet) => {
            let name_it = match (sheet.to_name, press) {
                (_, None) => None,
                (Some(at), Some(press)) => find(SHEET_NAME, press).map(|yes| yes.then_some(at)),
                (None, Some(press)) => find(SHEET, press).map(|()| None),
            };
            match name_it {
                None => {
                    let reply = read_box(pages, drawn, About::Sheet, press);
                    (Some(Over::Sheet(sheet)), reply)
                }
                Some(None) => (None, Reply::Taken),
                Some(Some(at)) => {
                    pages.open_cards(scene, at);
                    return Reply::Taken;
                }
            }
        }
        Over::Sure(sure, of) => match press.and_then(|press| find(SURE, press)) {
            Some(true) => return Reply::Ask(pages.agree(sure)),
            Some(false) => (None, Reply::Taken),
            None => (Some(Over::Sure(sure, of)), Reply::Ignored),
        },
        Over::Amount(amount, of) => match press.and_then(|press| find(AMOUNT, press)) {
            Some(AmountKey::By(by)) => {
                let now = (i64::from(amount.now) + by)
                    .clamp(i64::from(amount.least), i64::from(amount.most));
                let now = u32::try_from(now).unwrap_or(amount.least);
                let amount = Amount { now, ..amount };
                (Some(Over::Amount(amount, of)), Reply::Taken)
            }
            Some(AmountKey::All) => {
                let now = amount.most;
                let amount = Amount { now, ..amount };
                (Some(Over::Amount(amount, of)), Reply::Taken)
            }
            Some(AmountKey::Pay) => return Reply::Ask(pages.pay(amount)),
            Some(AmountKey::Back) => (None, Reply::Taken),
            None => (Some(Over::Amount(amount, of)), Reply::Ignored),
        },
        Over::Faces { row } => {
            let faces = chart::faces(scene);
            match picking(press, row, faces.len()) {
                Picking::To(row) => (Some(Over::Faces { row }), Reply::Taken),
                Picking::Use => {
                    pages.over = Some(Over::Faces { row });
                    return match faces.get(row) {
                        Some(face) => reply(pages.face(face)),
                        None => Reply::Taken,
                    };
                }
                Picking::Close => (None, Reply::Taken),
                Picking::Nothing => {
                    let reply = read_box(pages, drawn, About::Picked(row), press);
                    (Some(Over::Faces { row }), reply)
                }
            }
        }
        Over::Counter { row } => {
            let keeps = scene.counter().map_or(&[][..], |counter| counter.keeps);
            match picking(press, row, keeps.len()) {
                Picking::To(row) => (Some(Over::Counter { row }), Reply::Taken),
                Picking::Use => match keeps.get(row) {
                    Some(kept) => {
                        pages.over = Some(Over::Counter { row });
                        return reply(pages.buy(scene, kept));
                    }
                    None => (None, Reply::Taken),
                },
                Picking::Close => (None, Reply::Taken),
                Picking::Nothing => {
                    let reply = read_box(pages, drawn, About::Picked(row), press);
                    (Some(Over::Counter { row }), reply)
                }
            }
        }
        Over::Cards(deck) => return card_key(pages, deck, event, press),
    };
    pages.over = over;
    reply
}

/// Read on in a box whose words do not fit.
fn read_box(pages: &mut Pages, drawn: &Drawn, about: About, press: Option<Press>) -> Reply {
    match press.and_then(|press| find(READ, press)) {
        Some(by) => {
            pages.read_on(about, drawn.reach, by);
            Reply::Taken
        }
        None => Reply::Ignored,
    }
}

fn card_key(
    pages: &mut Pages,
    mut deck: super::cards::Deck,
    event: &ParsedInput,
    press: Option<Press>,
) -> Reply {
    let turn = press.and_then(|press| find(TURN, press));
    let close = press.and_then(|press| find(CLOSE, press));
    let mut answer = Reply::Taken;
    match (deck.wants(), turn) {
        (_, Some(by)) => deck.turn(by),
        (Wants::Reading, None) => {
            let arrow = press.and_then(|press| find(TURN_ARROWS, press));
            match (close, arrow) {
                (Some(()), _) => return Reply::Taken,
                (None, Some(by)) => deck.turn(by),
                (None, None) => answer = Reply::Ignored,
            }
        }
        (Wants::Waiting, None) => {
            if close.is_some() {
                return Reply::Taken;
            }
        }
        (Wants::Typing, None) => {
            let Some(input) = deck.input() else {
                return Reply::Taken;
            };
            let before = input.clone();
            match handle_single_line_edit(input, event, SUGGESTED_NAME_MAX) {
                EditOutcome::Submit => match deck.send() {
                    Some(Ok(ask)) => answer = Reply::Ask(ask),
                    Some(Err(why)) => pages.say(Tone::Bad, bad_name(why)),
                    None => {}
                },
                EditOutcome::Cancel => return Reply::Taken,
                EditOutcome::Handled => {
                    if !cards::fits(input) {
                        *input = before;
                    }
                }
                // A key the field has no use for is not the page's either.
                EditOutcome::Ignored => {}
            }
        }
    }
    pages.over = Some(Over::Cards(deck));
    answer
}

fn bad_name(why: BadName) -> String {
    match why {
        BadName::Empty => "A name needs at least a letter.".to_string(),
        BadName::TooLong => format!("A name has {SUGGESTED_NAME_MAX} characters at most."),
        BadName::Unprintable => "Not every character of that can be shown.".to_string(),
    }
}

/// A left click picks what it lands on: a page, a row, a sector. It never
/// does anything to it. The terminal reports cells from 1.
fn handle_mouse(pages: &mut Pages, scene: &Scene<'_>, drawn: &Drawn, mouse: MouseEvent) -> Reply {
    let Some(tab) = pages.tab(scene) else {
        return Reply::Ignored;
    };
    let total = row_count(scene, tab);
    let (MouseEventKind::Down, Some(MouseButton::Left)) = (mouse.kind, mouse.button) else {
        return Reply::Ignored;
    };
    let (Some(x), Some(y)) = (mouse.x.checked_sub(1), mouse.y.checked_sub(1)) else {
        return Reply::Ignored;
    };
    let spot = drawn.spot_at(x, y);
    match (&mut pages.over, spot) {
        (Some(Over::Faces { row }), Some(Spot::Row(picked)))
            if picked < chart::faces(scene).len() =>
        {
            *row = picked;
        }
        (Some(Over::Counter { row }), Some(Spot::Row(picked)))
            if scene
                .counter()
                .is_some_and(|counter| picked < counter.keeps.len()) =>
        {
            *row = picked;
        }
        (
            Some(
                Over::Sheet(_)
                | Over::Sure(..)
                | Over::Amount(..)
                | Over::Cards(_)
                | Over::Faces { .. }
                | Over::Counter { .. },
            ),
            _,
        ) => return Reply::Ignored,
        (None, Some(Spot::Tab(tab))) => {
            pages.notice = None;
            pages.open(scene, tab);
        }
        (None, Some(Spot::Row(row))) => match tab {
            Tab::Event if row < choices(scene).len() => pages.pick_choice(scene, row),
            Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew | Tab::House if row < total => {
                pages.pick_row(tab, row);
            }
            Tab::Event
            | Tab::Ship
            | Tab::Fitting
            | Tab::Store
            | Tab::Crew
            | Tab::House
            | Tab::Log
            | Tab::End
            | Tab::Chart => return Reply::Ignored,
        },
        (None, None) => match drawn.map.and_then(|grid| grid.sector_at(x, y)) {
            Some(at) => pages.look_at(scene, at),
            None => return Reply::Ignored,
        },
    }
    Reply::Taken
}

fn press(event: &ParsedInput) -> Option<Press> {
    match event {
        ParsedInput::Byte(byte) => Some(Key(byte.to_ascii_lowercase())),
        ParsedInput::Char(ch) if ch.is_ascii() => Some(Key((*ch as u8).to_ascii_lowercase())),
        ParsedInput::Arrow(key) => Some(Arrow(*key)),
        ParsedInput::ShiftArrow(key) => Some(ShiftArrow(*key)),
        ParsedInput::BackTab => Some(BackTab),
        ParsedInput::PageUp => Some(PageUp),
        ParsedInput::PageDown => Some(PageDown),
        _ => None,
    }
}

fn find<K: Copy>(table: &[Binding<K>], press: Press) -> Option<K> {
    table
        .iter()
        .find(|binding| binding.on.contains(&press))
        .map(|binding| binding.does)
}
