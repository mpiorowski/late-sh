//! One session's side of the atlas: the service, what it last said, and the
//! page while it is open. The root holds an [`AtlasState`] and calls it to
//! open and close, tick, draw, and take a key; everything between a key and
//! a command, and between an answer and what the page does about it, is
//! here. Nothing here waits on the service: a command is sent, and its
//! answer comes back on a tick.

use std::cell::Cell;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use ratatui::{Frame, layout::Rect};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use super::expedition::Reach;
use super::input::{self, Reply};
use super::name::SiteName;
use super::records::{AtlasSnapshot, PlayerShip};
use super::state::{Ask, Helm};
use super::svc::{AtlasCommand, AtlasDone, AtlasEvent, AtlasService, Gift, Split};
use super::ui::{self, AtlasView, LAST_MINUTES, MapGrid};
use super::view::{self, Sight};
use super::{banner_ui, card_ui};
use crate::app::common::primitives::{Banner, Screen, draw_centered_note};
use crate::app::input::ParsedInput;
use crate::app::state::App;

pub struct AtlasState {
    svc: AtlasService,
    user_id: Uuid,
    username: String,
    map_rx: watch::Receiver<Option<Arc<AtlasSnapshot>>>,
    event_rx: broadcast::Receiver<AtlasEvent>,
    /// While the atlas is the screen on show, and only then.
    page: Option<Page>,
}

/// What a tick came to.
pub struct AtlasTick {
    pub banner: Option<Banner>,
    /// Ships land and sectors light up with nobody pressing a key.
    pub changed: bool,
}

struct Page {
    /// `None` until this replica has read the map.
    map: Option<Map>,
    hand: Hand,
    /// The clock as the ships were last drawn against it.
    beat: Option<i64>,
    /// Where the map was last drawn, for clicks.
    grid: Cell<Option<MapGrid>>,
}

/// The shared map, and what of it this player is shown.
struct Map {
    snapshot: Arc<AtlasSnapshot>,
    reach: Reach,
    sight: Sight,
}

/// The player's own ship and the hand on it.
enum Hand {
    /// Asked for, not read yet.
    Waiting,
    /// Could not be read.
    Unread,
    Ready {
        ship: PlayerShip,
        helm: Helm,
    },
}

/// What a key came to, for the root.
enum Pressed {
    Ignored,
    Taken,
    Say(Banner),
    Leave,
}

impl AtlasState {
    pub fn new(svc: AtlasService, user_id: Uuid, username: String) -> AtlasState {
        AtlasState {
            map_rx: svc.subscribe_snapshot(),
            event_rx: svc.subscribe_events(),
            svc,
            user_id,
            username,
            page: None,
        }
    }

    /// The atlas is on show: read the player's ship, and take the map as it
    /// is known.
    pub fn open(&mut self) {
        let mut page = Page {
            map: None,
            hand: Hand::Waiting,
            beat: None,
            grid: Cell::new(None),
        };
        self.read_map(&mut page);
        self.page = Some(page);
        self.load_ship();
    }

    pub fn close(&mut self) {
        self.page = None;
    }

    /// Take what the service said since the last tick.
    pub fn tick(&mut self) -> AtlasTick {
        // The events first: the map is refreshed before an answer is sent,
        // so the map read after them holds what they are about.
        let (events, missed) = self.drain_events();
        let Some(mut page) = self.page.take() else {
            return AtlasTick {
                banner: None,
                changed: false,
            };
        };
        let mut banner = None;
        let mut changed = !events.is_empty();
        if self.map_is_stale(&page) {
            self.read_map(&mut page);
            changed = true;
            // A ship that lands is not announced: it leaves the map, and
            // the landing is on the player's own ship.
            if page.ship_moved(self.user_id) {
                self.load_ship();
            }
        }
        if missed {
            self.load_ship();
        }
        for event in events {
            banner = self.take_event(&mut page, event).or(banner);
        }
        let beat = page.beat(Utc::now());
        changed |= page.beat != beat;
        page.beat = beat;
        self.page = Some(page);
        AtlasTick { banner, changed }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let Some(page) = &self.page else {
            return;
        };
        const BACK: &str = "Esc goes back to the Games hub.";
        let grid = match (&page.map, &page.hand) {
            (None, _) => {
                draw_centered_note(frame, area, &["Reading the map.", BACK]);
                None
            }
            (Some(_), Hand::Waiting) => {
                draw_centered_note(frame, area, &["Reading your ship.", BACK]);
                None
            }
            (Some(_), Hand::Unread) => {
                draw_centered_note(
                    frame,
                    area,
                    &["Your ship could not be read. Open the atlas again.", BACK],
                );
                None
            }
            (Some(map), Hand::Ready { ship, helm }) => {
                self.draw_page(frame, area, map, ship, helm, Utc::now())
            }
        };
        page.grid.set(grid);
    }

    fn draw_page(
        &self,
        frame: &mut Frame,
        area: Rect,
        map: &Map,
        ship: &PlayerShip,
        helm: &Helm,
        now: DateTime<Utc>,
    ) -> Option<MapGrid> {
        let mine = ship
            .aloft
            .as_ref()
            .map(|voyage| view::trip(Some(self.username.clone()), voyage));
        let keys = input::hints(helm);
        let grid = ui::draw(
            frame,
            area,
            &AtlasView {
                world: &map.snapshot.world,
                chart: &map.snapshot.chart,
                bases: &map.snapshot.bases,
                rising: &map.sight.rising,
                finds: &map.sight.finds,
                mine: mine.as_ref(),
                others: &map.sight.others,
                reach: map.reach,
                cursor: helm.cursor(),
                ship: ship.points,
                draft: helm.draft(),
                focus: helm.focus(),
                salvage: ship.salvage,
                reports: ship.landings.len(),
                now,
                keys: &keys,
            },
        );
        if let Some(card) = helm.card(&keys) {
            card_ui::draw(frame, area, &card);
        }
        grid
    }

    /// This player's events, and whether any were lost to a slow tick.
    fn drain_events(&mut self) -> (Vec<AtlasEvent>, bool) {
        use broadcast::error::TryRecvError;
        let mut mine = Vec::new();
        let mut missed = false;
        loop {
            match self.event_rx.try_recv() {
                Ok(event) if event.user_id() == self.user_id => mine.push(event),
                Ok(_) => {}
                Err(TryRecvError::Lagged(_)) => missed = true,
                Err(TryRecvError::Empty | TryRecvError::Closed) => return (mine, missed),
            }
        }
    }

    /// A newer map, or a player whose reach is not what it was.
    fn map_is_stale(&self, page: &Page) -> bool {
        self.map_rx.has_changed().unwrap_or(false)
            || page
                .map
                .as_ref()
                .is_some_and(|map| map.reach != self.svc.reach(self.user_id))
    }

    fn read_map(&mut self, page: &mut Page) {
        let reach = self.svc.reach(self.user_id);
        page.map = self.map_rx.borrow_and_update().clone().map(|snapshot| Map {
            sight: Sight::of(&snapshot, self.user_id, reach),
            reach,
            snapshot,
        });
    }

    fn load_ship(&self) {
        self.svc.load_ship_task(self.user_id, self.username.clone());
    }

    fn act(&self, command: AtlasCommand) -> Pressed {
        self.svc
            .act_task(self.user_id, self.username.clone(), command);
        Pressed::Taken
    }

    fn take_event(&self, page: &mut Page, event: AtlasEvent) -> Option<Banner> {
        match event {
            AtlasEvent::Ship { ship, .. } => page.take_ship(ship),
            AtlasEvent::Done { done, .. } => Some(self.take_done(page, done)),
            AtlasEvent::Refused { refusal, .. } => {
                page.name_refused();
                Some(banner_ui::refused(refusal, self.svc.reach(self.user_id)))
            }
            AtlasEvent::Failed { .. } => match &page.hand {
                // The first read of the ship: the page says it.
                Hand::Waiting | Hand::Unread => {
                    page.hand = Hand::Unread;
                    None
                }
                Hand::Ready { .. } => {
                    page.name_refused();
                    Some(banner_ui::failed())
                }
            },
        }
    }

    fn take_done(&self, page: &mut Page, done: AtlasDone) -> Banner {
        match done {
            AtlasDone::Launched(voyage) => {
                if let Hand::Ready { helm, .. } = &mut page.hand {
                    helm.launched();
                }
                banner_ui::launched(voyage)
            }
            AtlasDone::Opened(landing) => {
                if let (Some(map), Hand::Ready { helm, .. }) = (&page.map, &mut page.hand) {
                    let mut cards =
                        view::landing_cards(&map.snapshot, &self.username, &landing).into_iter();
                    if let Some(first) = cards.next() {
                        helm.show_finds(first, cards.collect());
                    }
                }
                banner_ui::opened(&landing)
            }
            AtlasDone::Named { at, slot, name } => {
                if let Hand::Ready { helm, .. } = &mut page.hand {
                    helm.name_kept(at, slot, name.as_str().to_string());
                }
                banner_ui::named(&name)
            }
            AtlasDone::Upgraded { to } => banner_ui::upgraded(to),
            AtlasDone::OutpostStarted { at, delivery } | AtlasDone::Delivered { at, delivery } => {
                banner_ui::delivered(at, delivery)
            }
        }
    }

    fn press(&mut self, press: impl FnOnce(&mut Helm, Option<MapGrid>) -> Reply) -> Pressed {
        let Some(page) = &mut self.page else {
            return Pressed::Ignored;
        };
        let (Some(_), Hand::Ready { helm, .. }) = (&page.map, &mut page.hand) else {
            return Pressed::Ignored;
        };
        match press(helm, page.grid.get()) {
            Reply::Ignored => Pressed::Ignored,
            Reply::Taken => Pressed::Taken,
            Reply::Ask(ask) => self.ask(ask),
        }
    }

    /// Do what the helm asked for, or say why there is nothing to do.
    fn ask(&mut self, ask: Ask) -> Pressed {
        let Some(Page {
            map: Some(map),
            hand: Hand::Ready { ship, helm },
            ..
        }) = &mut self.page
        else {
            return Pressed::Ignored;
        };
        match ask {
            Ask::Launch { target, loadout } => self.act(AtlasCommand::Launch {
                target,
                split: Split {
                    fuel: loadout.fuel().0,
                    scanner: loadout.scanner(),
                    hold: loadout.hold(),
                },
            }),
            Ask::OpenLanded => match ship.landings.first() {
                Some(landing) => {
                    let trip_id = landing.trip_id;
                    self.act(AtlasCommand::Open { trip_id })
                }
                None => Pressed::Say(banner_ui::no_report()),
            },
            Ask::ShowFinds { at } => {
                let mut cards =
                    view::sector_cards(&map.snapshot, self.user_id, map.reach, at).into_iter();
                match cards.next() {
                    Some(first) => {
                        helm.show_finds(first, cards.collect());
                        Pressed::Taken
                    }
                    None => Pressed::Say(banner_ui::no_finds(at, map.reach)),
                }
            }
            Ask::KeepName { at, slot, name } => match SiteName::parse(&name) {
                Ok(name) => self.act(AtlasCommand::Name { at, slot, name }),
                Err(why) => {
                    helm.name_refused();
                    Pressed::Say(banner_ui::bad_name(why))
                }
            },
            Ask::UpgradeShip => self.act(AtlasCommand::Upgrade),
            Ask::StartOutpost { at } => match Gift::new(ship.salvage) {
                Some(gift) => self.act(AtlasCommand::StartOutpost { at, gift }),
                None => Pressed::Say(banner_ui::no_salvage()),
            },
            Ask::GiveSalvage { to } => match Gift::new(ship.salvage) {
                Some(gift) => self.act(AtlasCommand::Deliver { at: to, gift }),
                None => Pressed::Say(banner_ui::no_salvage()),
            },
            Ask::Leave => Pressed::Leave,
        }
    }
}

impl Page {
    /// Whether the map and the player's own ship disagree on it being in
    /// the air: it landed, or another session of theirs launched it.
    fn ship_moved(&self, player: Uuid) -> bool {
        match (&self.map, &self.hand) {
            (Some(map), Hand::Ready { ship, .. }) => {
                let in_the_air = map.snapshot.aloft.iter().any(|ship| {
                    ship.captain
                        .as_ref()
                        .is_some_and(|captain| captain.user_id == player)
                });
                in_the_air != ship.aloft.is_some()
            }
            (None, _) | (Some(_), Hand::Waiting | Hand::Unread) => false,
        }
    }

    /// The ship as it is now. One that has come back since it was last read,
    /// or since the player was last here, is worth a banner.
    fn take_ship(&mut self, ship: PlayerShip) -> Option<Banner> {
        let known = match &self.hand {
            Hand::Ready { ship, .. } => ship.landings.as_slice(),
            Hand::Waiting | Hand::Unread => &[],
        };
        let back = ship
            .landings
            .iter()
            .any(|landing| !known.iter().any(|old| old.trip_id == landing.trip_id));
        match &mut self.hand {
            Hand::Ready { ship: held, helm } => {
                helm.fit(ship.points);
                *held = ship;
            }
            Hand::Waiting | Hand::Unread => {
                self.hand = Hand::Ready {
                    helm: Helm::new(ship.points),
                    ship,
                };
            }
        }
        match back {
            true => Some(banner_ui::ship_back()),
            false => None,
        }
    }

    /// Whatever was asked for did not happen; if it was a name, it can be
    /// typed again.
    fn name_refused(&mut self) {
        match &mut self.hand {
            Hand::Waiting | Hand::Unread => {}
            Hand::Ready { helm, .. } => helm.name_refused(),
        }
    }

    /// The step of the clock the ships are drawn at; a frame is due when it
    /// moves. Ships move and count down with no event behind them, so this
    /// is a cadence: a second while one is about to land, a minute while
    /// any is out, and none on an empty sky.
    fn beat(&self, now: DateTime<Utc>) -> Option<i64> {
        let (Some(map), Hand::Ready { ship, .. }) = (&self.map, &self.hand) else {
            return None;
        };
        let next = map
            .sight
            .others
            .iter()
            .map(|trip| trip.lands_at)
            .chain(ship.aloft.map(|voyage| voyage.lands_at))
            .min()?;
        Some(match next - now < LAST_MINUTES {
            true => now.timestamp(),
            false => now.timestamp() / 60,
        })
    }
}

/// A key or a click on the atlas, for the root's dispatch. `false` leaves it
/// to the global keys.
pub(crate) fn handle_event(app: &mut App, event: &ParsedInput) -> bool {
    let pressed = app
        .atlas
        .press(|helm, grid| input::handle_event(helm, grid, event));
    finish(app, pressed)
}

/// A lone Esc, which closes what is on top before it closes the page. With
/// nothing read yet there is only the page.
pub(crate) fn handle_escape(app: &mut App) {
    let pressed = app.atlas.press(|helm, _| input::handle_escape(helm));
    if !finish(app, pressed) {
        app.set_screen(Screen::Games);
    }
}

fn finish(app: &mut App, pressed: Pressed) -> bool {
    match pressed {
        Pressed::Ignored => false,
        Pressed::Taken => true,
        Pressed::Say(banner) => {
            app.banner = Some(banner);
            true
        }
        Pressed::Leave => {
            app.set_screen(Screen::Games);
            true
        }
    }
}
