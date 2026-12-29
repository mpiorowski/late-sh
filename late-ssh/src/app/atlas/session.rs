//! One session's side of the atlas. The root holds an [`AtlasState`] and
//! calls it to open and close, tick, draw, take a key, and draw the card on
//! the Games hub; what is behind that is put together here: the flight deck
//! (`cockpit/`), the pages (`pages/`) and the fight's screen
//! (`fight/screen/`), of which one has the page and the keys at a time.
//!
//! Nothing here waits on the service: an order is sent, and its answer comes
//! back on a tick.

use std::cell::RefCell;
use std::time::Duration;

use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};
use uuid::Uuid;

use super::cockpit::fight::FightOn;
use super::cockpit::glance::Glance;
use super::cockpit::session::{Asked, Cockpit, Helm, News, OwnCaptain};
use super::fight::screen as fight_screen;
use super::fight::screen::state::Alarms;
use super::landing_ui;
use super::pages;
use super::pages::input::Reply;
use super::pages::scene::Scene;
use super::pages::state::{Ask, Pages};
use super::service::command::{CaptainAnswer, CaptainCommand, CaptainRefusal};
use super::service::queue::Queue;
use super::ship::captain::Captain;
use super::svc::AtlasService;
use super::ui::{Hint, Stays, draw_keys};
use super::unit::{CaptainId, ExpeditionId};
use super::voyage::model::HelmOrder;
use crate::app::common::primitives::{Banner, Screen, draw_centered_note};
use crate::app::common::theme;
use crate::app::input::{MouseEventKind, ParsedInput};
use crate::app::state::App;

const BACK: &str = "Esc goes back to the Games hub.";
const GO_ON: [Hint; 1] = [Hint {
    key: "any key",
    words: "go on",
    stays: Stays::Always,
}];
const ESC: ParsedInput = ParsedInput::Byte(0x1B);

pub struct AtlasState {
    svc: AtlasService,
    user_id: Uuid,
    username: String,
    queue: Queue,
    /// What stops a fight's clock, as the player last set it.
    alarms: Alarms,
    show: Show,
}

/// What of the atlas is on show.
enum Show {
    Nothing,
    Card(Glance),
    Page(Box<Page>),
}

struct Page {
    cockpit: Cockpit,
    pages: Pages,
    drawn: RefCell<Drawn>,
}

/// Where the last frame put things, for the mouse. What it put there is
/// nowhere once another stage is on.
#[derive(Default)]
enum Drawn {
    /// Nothing to click on.
    #[default]
    Nothing,
    Pages(pages::ui::Drawn),
    Fight(fight_screen::ui::Drawn),
    /// A fight there was no room for.
    FightUnseen,
}

/// What a tick came to.
pub struct AtlasTick {
    pub banner: Option<Banner>,
    /// Ships land and sectors light up with nobody pressing a key.
    pub changed: bool,
}

/// What has the page and the keys.
enum Stage<'a> {
    /// Nothing to show yet, and why.
    Note(&'static [&'static str]),
    Fight(FightOn<'a>),
    Pages(Scene<'a>),
}

/// What a key came to, for the root.
enum Pressed {
    Ignored,
    Taken,
    Leave,
}

impl AtlasState {
    pub fn new(svc: AtlasService, user_id: Uuid, username: String) -> AtlasState {
        AtlasState {
            svc,
            user_id,
            username,
            queue: Queue::default(),
            alarms: Alarms::AT_FIRST,
            show: Show::Nothing,
        }
    }

    /// The atlas is the screen on show: read the captain and reach for the
    /// helm.
    pub fn open(&mut self) {
        self.show = Show::Page(Box::new(Page {
            cockpit: Cockpit::open(
                self.svc.clone(),
                self.queue.clone(),
                self.user_id,
                self.username.clone(),
                self.alarms,
                Utc::now(),
            ),
            pages: Pages::default(),
            drawn: RefCell::default(),
        }));
    }

    /// It is no more. The helm goes with the cockpit, and a fight that runs
    /// is stored as it stands.
    pub fn close(&mut self) {
        if let Show::Page(page) = &self.show {
            self.alarms = page.cockpit.alarms();
        }
        self.show = Show::Nothing;
    }

    /// Take what the service said since the last tick. `is_card_on_show` is
    /// whether the hub draws the atlas' card, which is told what is new only
    /// while it does; `is_covered` whether something of the app's lies over
    /// the page, under which no fight goes on.
    pub fn tick(&mut self, is_card_on_show: bool, is_covered: bool) -> AtlasTick {
        let now = Utc::now();
        match (&mut self.show, is_card_on_show) {
            (Show::Page(page), _) => return page.tick(now, is_covered),
            (Show::Card(glance), true) => {
                return AtlasTick {
                    banner: None,
                    changed: glance.tick(now),
                };
            }
            (Show::Nothing, true) => {
                self.show = Show::Card(Glance::new(
                    self.svc.clone(),
                    self.user_id,
                    self.username.clone(),
                ));
            }
            (Show::Card(_), false) => self.show = Show::Nothing,
            (Show::Nothing, false) => {}
        }
        AtlasTick {
            banner: None,
            changed: false,
        }
    }

    /// How soon the app has to tick again for a fight that runs, a beat
    /// being due on time. `None` while none does.
    pub fn wakes_in(&self) -> Option<Duration> {
        match &self.show {
            Show::Page(page) => page.cockpit.wakes_in(),
            Show::Nothing | Show::Card(_) => None,
        }
    }

    /// Whether a name is being typed, which every key belongs to.
    pub fn is_typing(&self) -> bool {
        match &self.show {
            Show::Page(page) => page.pages.is_typing(),
            Show::Nothing | Show::Card(_) => false,
        }
    }

    /// The terminal has another size: what the last frame drew is not where
    /// it was.
    pub fn forget_drawn(&mut self) {
        if let Show::Page(page) = &mut self.show {
            *page.drawn.get_mut() = Drawn::Nothing;
        }
    }

    /// `web_url` is the site's own address (`Config::web_url`).
    pub fn draw(&self, frame: &mut Frame, area: Rect, web_url: &str) {
        match &self.show {
            Show::Page(page) => page.draw(frame, area, web_url, Utc::now()),
            Show::Nothing | Show::Card(_) => {}
        }
    }

    /// The card on the hub, scrolled `scroll` rows; how far it could scroll.
    pub fn draw_card(&self, frame: &mut Frame, area: Rect, scroll: u16) -> u16 {
        let now = Utc::now();
        let known = match &self.show {
            Show::Card(glance) => glance.known(),
            Show::Nothing | Show::Page(_) => None,
        };
        let news = known.map(|(house, state)| {
            landing_ui::news(&Scene {
                me: CaptainId(self.user_id),
                captain: &state.captain,
                reports: &state.reports,
                house,
                clock: self.svc.clock(now),
            })
        });
        landing_ui::draw_card(frame, area, scroll, &news.unwrap_or_default(), now)
    }

    fn page(&mut self) -> Option<&mut Page> {
        match &mut self.show {
            Show::Page(page) => Some(page),
            Show::Nothing | Show::Card(_) => None,
        }
    }
}

impl Page {
    fn tick(&mut self, now: DateTime<Utc>, is_covered: bool) -> AtlasTick {
        let is_unseen = match self.drawn.get_mut() {
            Drawn::FightUnseen => true,
            Drawn::Nothing | Drawn::Pages(_) | Drawn::Fight(_) => is_covered,
        };
        if is_unseen {
            self.cockpit.hold_fight();
        }
        let tick = self.cockpit.tick(now);
        let mut banner = None;
        for news in tick.news {
            let before = tick.before.as_deref().map(|state| &state.captain);
            match news {
                News::Answer(answer) => self.answered(&answer, before, now),
                // As good as one that says so: nobody knows.
                News::NoAnswer => self.answered(&CaptainAnswer::Failed, before, now),
                News::ShipIn { .. } | News::Refuelled => {
                    if let (Some(before), Some(scene)) = (before, scene(&self.cockpit, now)) {
                        self.pages.looked_again(before, &scene);
                    }
                }
                News::HelmLost => {
                    banner = Some(Banner::info("Another session of yours took the helm."));
                }
                News::CutOff => {
                    banner = Some(Banner::info(
                        "The game was updated: your ship slipped away to where it came from, and lost nothing.",
                    ));
                }
            }
        }
        AtlasTick {
            changed: tick.is_changed || banner.is_some(),
            banner,
        }
    }

    /// `before` is the captain before the answer, where it changed them.
    fn answered(&mut self, answer: &CaptainAnswer, before: Option<&Captain>, now: DateTime<Utc>) {
        if let Some(scene) = scene(&self.cockpit, now) {
            self.pages
                .answered(answer, before.unwrap_or(scene.captain), &scene);
        }
    }

    fn draw(&self, frame: &mut Frame, area: Rect, web_url: &str, now: DateTime<Utc>) {
        let drawn = match stage(&self.cockpit, &self.pages, now) {
            Stage::Note(words) => {
                draw_centered_note(frame, area, words);
                Drawn::Nothing
            }
            Stage::Fight(fight) => {
                let drawn = fight_screen::ui::draw(frame, area, fight.desk, &fight.view);
                // The fight has no key of its own left by then.
                if fight.is_settled && area.height > 0 {
                    draw_keys(frame, area, area.height - 1, &GO_ON);
                }
                match fight_screen::ui::fits(area) {
                    true => Drawn::Fight(drawn),
                    false => Drawn::FightUnseen,
                }
            }
            Stage::Pages(scene) => {
                let (note, area) = match self.cockpit.helm() {
                    Helm::Elsewhere => helm_note_and_rest(area),
                    Helm::Reaching | Helm::Ours => (None, area),
                };
                if let Some(note) = note {
                    frame.render_widget(helm_note(), note);
                }
                Drawn::Pages(pages::ui::draw(frame, area, &self.pages, &scene, web_url))
            }
        };
        self.drawn.replace(drawn);
    }

    fn press(&mut self, event: &ParsedInput, now: DateTime<Utc>) -> Pressed {
        let is_reading = self.pages.is_reading();
        if self.cockpit.helm() == Helm::Elsewhere && !is_reading && is_take_over(event) {
            self.cockpit.take_over(now);
            return Pressed::Taken;
        }
        let scene = match stage(&self.cockpit, &self.pages, now) {
            Stage::Note(_) => return Pressed::Ignored,
            Stage::Fight(_) => return self.press_fight(event, now),
            Stage::Pages(scene) => scene,
        };
        // The last order's answer may change what this key would mean, but
        // for the ones that lead out.
        if self.cockpit.is_busy() && !is_way_out(event) {
            return Pressed::Taken;
        }
        let nothing = pages::ui::Drawn::default();
        let drawn = match self.drawn.get_mut() {
            Drawn::Pages(drawn) => &*drawn,
            Drawn::Nothing | Drawn::Fight(_) | Drawn::FightUnseen => &nothing,
        };
        let ask = match pages::input::handle(&mut self.pages, &scene, drawn, event) {
            Reply::Ignored => return Pressed::Ignored,
            Reply::Taken => return Pressed::Taken,
            Reply::Ask(ask) => ask,
        };
        let command = match ask {
            Ask::Command(command) => command,
            Ask::SendOut { target } => CaptainCommand::Helm(HelmOrder::SendOut {
                id: ExpeditionId(Uuid::now_v7()),
                target,
            }),
            Ask::Leave => return Pressed::Leave,
        };
        match self.cockpit.ask(command, now) {
            Asked::Taken => {}
            Asked::NotAtTheHelm => {
                let refusal = CaptainAnswer::Refused(CaptainRefusal::NotAtTheHelm);
                self.answered(&refusal, None, now);
            }
            // Only a fight that is about to start gets here.
            Asked::Busy => self.answered(&CaptainAnswer::Failed, None, now),
        }
        Pressed::Taken
    }

    /// Once the end of a fight is on the captain the next key puts the board
    /// away, and what came of it is up on the pages.
    fn press_fight(&mut self, event: &ParsedInput, now: DateTime<Utc>) -> Pressed {
        let nothing = fight_screen::ui::Drawn::default();
        let drawn = match self.drawn.get_mut() {
            Drawn::Fight(drawn) => &*drawn,
            Drawn::Nothing | Drawn::Pages(_) | Drawn::FightUnseen => &nothing,
        };
        if self.cockpit.press_fight(drawn, event, now) {
            return Pressed::Taken;
        }
        let is_settled = self.cockpit.fight().is_some_and(|fight| fight.is_settled);
        if is_settled && is_go_on(event) {
            self.cockpit.put_fight_away();
            return Pressed::Taken;
        }
        match is_slip(event) {
            true => Pressed::Taken,
            false => Pressed::Ignored,
        }
    }
}

/// The scene of a page, once there is a map and a captain.
fn scene(cockpit: &Cockpit, now: DateTime<Utc>) -> Option<Scene<'_>> {
    let house = cockpit.house()?;
    match cockpit.captain() {
        OwnCaptain::Waiting | OwnCaptain::Unread => None,
        OwnCaptain::Known(state) => Some(Scene {
            me: cockpit.me(),
            captain: &state.captain,
            reports: &state.reports,
            house,
            clock: cockpit.clock(now),
        }),
    }
}

/// A fight waits for the page that led to it to be read. One that is over
/// does not make way for the page that says what came of it: the player
/// sees how it ended first.
fn stage<'a>(cockpit: &'a Cockpit, pages: &Pages, now: DateTime<Utc>) -> Stage<'a> {
    let Some(scene) = scene(cockpit, now) else {
        return Stage::Note(match (cockpit.house(), cockpit.captain()) {
            (None, _) => &["Reading the map.", BACK],
            (Some(_), OwnCaptain::Unread) => {
                &["Your ship could not be read. It is tried again.", BACK]
            }
            (Some(_), OwnCaptain::Waiting | OwnCaptain::Known(_)) => &["Reading your ship.", BACK],
        });
    };
    if let Some(fight) = cockpit.fight()
        && (!pages.is_reading() || fight.view.end.is_some())
    {
        return Stage::Fight(fight);
    }
    if !scene.is_in_a_fight() || pages.is_reading() {
        return Stage::Pages(scene);
    }
    // The captain is in a fight that is not played here.
    Stage::Note(match cockpit.helm() {
        Helm::Reaching | Helm::Ours => &["Taking the helm.", BACK],
        Helm::Elsewhere => &[
            "Your ship is in a fight, and another session of yours is at the helm.",
            "r takes the helm.",
            BACK,
        ],
    })
}

/// The row that says who has the helm, where there is one to spare, and what
/// is left for the page.
fn helm_note_and_rest(area: Rect) -> (Option<Rect>, Rect) {
    match area.height > PAGE_ROWS {
        true => (
            Some(Rect { height: 1, ..area }),
            Rect {
                y: area.y + 1,
                height: area.height - 1,
                ..area
            },
        ),
        false => (None, area),
    }
}

/// The rows a page needs.
const PAGE_ROWS: u16 = 20;

fn helm_note() -> Paragraph<'static> {
    Paragraph::new(Line::from(Span::styled(
        "Another session of yours is at the helm. r takes it.",
        Style::default().fg(theme::AMBER()),
    )))
}

fn is_take_over(event: &ParsedInput) -> bool {
    matches!(
        event,
        ParsedInput::Char('r' | 'R') | ParsedInput::Byte(b'r' | b'R')
    )
}

/// Any key or a click, and not the pointer on its way over the page or what
/// the terminal says by itself.
fn is_go_on(event: &ParsedInput) -> bool {
    match event {
        ParsedInput::Mouse(mouse) => mouse.kind == MouseEventKind::Down,
        ParsedInput::Char(_)
        | ParsedInput::Byte(_)
        | ParsedInput::Arrow(_)
        | ParsedInput::CtrlArrow(_)
        | ParsedInput::ShiftArrow(_)
        | ParsedInput::AltArrow(_)
        | ParsedInput::CtrlShiftArrow(_)
        | ParsedInput::Delete
        | ParsedInput::CtrlBackspace
        | ParsedInput::CtrlDelete
        | ParsedInput::BackTab
        | ParsedInput::AltEnter
        | ParsedInput::AltS
        | ParsedInput::AltA
        | ParsedInput::AltC
        | ParsedInput::AltJ
        | ParsedInput::AltK
        | ParsedInput::AltDigit(_)
        | ParsedInput::F4
        | ParsedInput::F5
        | ParsedInput::PageUp
        | ParsedInput::PageDown
        | ParsedInput::End
        | ParsedInput::Home => true,
        ParsedInput::Paste(_)
        | ParsedInput::FocusGained
        | ParsedInput::FocusLost
        | ParsedInput::TerminalVersion(_)
        | ParsedInput::TerminalCapabilities(_)
        | ParsedInput::DeviceAttributes(_) => false,
    }
}

/// What leads out of the atlas and asks nothing of the game: back, and the
/// app's pages by number.
fn is_way_out(event: &ParsedInput) -> bool {
    *event == ESC || is_page_or_quit(event)
}

/// The global keys that would take the player away: the pages by number and
/// in turn, and quitting. In a fight they are a slip in a hurry, `Tab` most
/// of all on its last beat; `Esc` is the way out.
fn is_slip(event: &ParsedInput) -> bool {
    is_page_or_quit(event)
        || matches!(
            event,
            ParsedInput::BackTab | ParsedInput::Byte(b'\t') | ParsedInput::Char('\t')
        )
}

fn is_page_or_quit(event: &ParsedInput) -> bool {
    matches!(
        event,
        ParsedInput::Byte(b'0'..=b'9' | b'q' | b'Q') | ParsedInput::Char('0'..='9' | 'q' | 'Q')
    )
}

/// A key or a click on the atlas, for the root's dispatch. `false` leaves it
/// to the global keys.
pub(crate) fn handle_event(app: &mut App, event: &ParsedInput) -> bool {
    let Some(page) = app.atlas.page() else {
        return false;
    };
    let pressed = page.press(event, Utc::now());
    finish(app, pressed)
}

/// A lone Esc, which closes what is on top before it closes the page. With
/// nothing read yet there is only the page, and a fight is left as it
/// stands.
pub(crate) fn handle_escape(app: &mut App) {
    if !handle_event(app, &ESC) {
        app.set_screen(Screen::Games);
    }
}

fn finish(app: &mut App, pressed: Pressed) -> bool {
    match pressed {
        Pressed::Ignored => false,
        Pressed::Taken => true,
        Pressed::Leave => {
            app.set_screen(Screen::Games);
            true
        }
    }
}
