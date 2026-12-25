//! The helm: one player's hand on the atlas. Where the cursor is, how the
//! ship is being packed, and what is up: the map, the packing, or a find's
//! card. Pure, and owned by the session. It never does anything about the
//! game: a key that wants something of it comes back as an [`Ask`]
//! (`input.rs`).

use chrono::NaiveDate;
use ratatui_textarea::{TextArea, WrapMode};

use super::card_ui::{CardView, Plate};
use super::expedition::{Loadout, ShipPoints};
use super::picture::{self, Picture};
use super::ui::{Draft, Gauge};
use super::world::{Coord, HEIGHT, HOME, Site, SiteSlot, WIDTH};
use crate::app::common::composer::new_themed_textarea;

/// What the player asks of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Launch {
        target: Coord,
        loadout: Loadout,
    },
    /// The next ship that is back and not looked at yet.
    OpenLanded,
    /// `name` for the find in `slot` of `at`, never empty.
    KeepName {
        at: Coord,
        slot: SiteSlot,
        name: String,
    },
    UpgradeShip,
    StartOutpost {
        at: Coord,
    },
    GiveSalvage {
        to: Coord,
    },
    /// Close the page.
    Leave,
}

/// A find as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardFind {
    pub at: Coord,
    pub site: Site,
    pub finder: String,
    pub found_on: NaiveDate,
}

pub struct Helm {
    cursor: Coord,
    ship: ShipPoints,
    /// Never more than `ship` in total.
    draft: Draft,
    pub(super) mode: Mode,
}

/// What the keys are for.
pub(super) enum Mode {
    Map,
    /// The gauge the arrows change.
    Packing(Gauge),
    Card(Box<Card>),
}

pub(super) struct Card {
    find: CardFind,
    /// Drawn once, when the card opens.
    picture: Picture,
    pub(super) name: CardName,
}

pub(super) enum CardName {
    Kept(String),
    Naming(Naming),
}

/// The finder's own find, before it has a name.
pub(super) struct Naming {
    slot: SiteSlot,
    pub(super) input: TextArea<'static>,
    suggested: String,
}

/// What a key does on the map.
#[derive(Clone, Copy)]
pub(super) enum MapKey {
    Move { columns: i32, rows: i32 },
    PackFirst,
    PackLast,
    Launch,
    OpenLanded,
    UpgradeShip,
    StartOutpost,
    GiveSalvage,
    Leave,
}

/// What a key does on the packing.
#[derive(Clone, Copy)]
pub(super) enum PackKey {
    /// To the gauge above or below, staying in the list.
    Up,
    Down,
    /// Through the list and back out to the map.
    Next,
    Previous,
    Load,
    Unload,
    Launch,
    Back,
}

impl Helm {
    /// On the map, at home, with `ship` packed for a trip: a point each in
    /// the scanner and the hold, the rest fuel.
    pub fn new(ship: ShipPoints) -> Helm {
        Helm {
            cursor: HOME,
            ship,
            draft: Draft {
                fuel: ship.get() - 2,
                scanner: 1,
                hold: 1,
            },
            mode: Mode::Map,
        }
    }

    pub fn cursor(&self) -> Coord {
        self.cursor
    }

    pub fn draft(&self) -> Draft {
        self.draft
    }

    pub fn focus(&self) -> Option<Gauge> {
        match &self.mode {
            Mode::Packing(gauge) => Some(*gauge),
            Mode::Map | Mode::Card(_) => None,
        }
    }

    /// The card that is up, with `keys` under it.
    pub fn card<'a>(&'a self, keys: &'a [(&'a str, &'a str)]) -> Option<CardView<'a>> {
        match &self.mode {
            Mode::Map | Mode::Packing(_) => None,
            Mode::Card(card) => Some(CardView {
                picture: &card.picture,
                site: card.find.site,
                at: card.find.at,
                plate: match &card.name {
                    CardName::Kept(name) => Plate::Named(name),
                    CardName::Naming(naming) => Plate::Naming {
                        input: &naming.input,
                        suggested: &naming.suggested,
                    },
                },
                finder: &card.find.finder,
                found_on: card.find.found_on,
                keys,
            }),
        }
    }

    /// The ship has `ship` points now. New ones are left for the player to
    /// place; with fewer, the hold gives first and the fuel last.
    pub fn fit(&mut self, ship: ShipPoints) {
        self.ship = ship;
        let mut over = self.packed().saturating_sub(ship.get());
        for gauge in [Gauge::Hold, Gauge::Scanner, Gauge::Fuel] {
            let points = self.gauge_mut(gauge);
            let taken = over.min(*points);
            *points -= taken;
            over -= taken;
        }
    }

    /// Put up the card of a find with a name.
    pub fn show_find(&mut self, find: CardFind, name: String) {
        self.put_up(find, CardName::Kept(name));
    }

    /// Put up the card of the player's own find in `slot`, to name it.
    pub fn name_find(&mut self, find: CardFind, slot: SiteSlot) {
        let naming = Naming {
            slot,
            input: new_themed_textarea("", WrapMode::None, true),
            suggested: find.site.suggested_name(),
        };
        self.put_up(find, CardName::Naming(naming));
    }

    /// Back to the map, whatever is up.
    pub fn show_map(&mut self) {
        self.mode = Mode::Map;
    }

    fn put_up(&mut self, find: CardFind, name: CardName) {
        self.mode = Mode::Card(Box::new(Card {
            picture: picture::draw(find.site.kind, find.site.seed),
            find,
            name,
        }));
    }

    pub(super) fn point_at(&mut self, at: Coord) {
        self.cursor = at;
    }

    pub(super) fn press_map(&mut self, key: MapKey) -> Option<Ask> {
        let at = self.cursor;
        match key {
            MapKey::Move { columns, rows } => {
                let along = |from: u8, by: i32, size: u8| {
                    (i32::from(from) + by).clamp(0, i32::from(size) - 1)
                };
                self.cursor =
                    Coord::new(along(at.x(), columns, WIDTH), along(at.y(), rows, HEIGHT))
                        .expect("a clamped cursor is on the map");
                None
            }
            MapKey::PackFirst => self.pack(Gauge::Fuel),
            MapKey::PackLast => self.pack(Gauge::Hold),
            MapKey::Launch => self.launch(),
            MapKey::OpenLanded => Some(Ask::OpenLanded),
            MapKey::UpgradeShip => Some(Ask::UpgradeShip),
            MapKey::StartOutpost => Some(Ask::StartOutpost { at }),
            MapKey::GiveSalvage => Some(Ask::GiveSalvage { to: at }),
            MapKey::Leave => Some(Ask::Leave),
        }
    }

    pub(super) fn press_pack(&mut self, gauge: Gauge, key: PackKey) -> Option<Ask> {
        match (key, gauge) {
            (PackKey::Up, Gauge::Fuel | Gauge::Scanner) => self.pack(Gauge::Fuel),
            (PackKey::Up, Gauge::Hold) => self.pack(Gauge::Scanner),
            (PackKey::Down, Gauge::Fuel) => self.pack(Gauge::Scanner),
            (PackKey::Down, Gauge::Scanner | Gauge::Hold) => self.pack(Gauge::Hold),
            (PackKey::Next, Gauge::Fuel) => self.pack(Gauge::Scanner),
            (PackKey::Next, Gauge::Scanner) => self.pack(Gauge::Hold),
            (PackKey::Previous, Gauge::Hold) => self.pack(Gauge::Scanner),
            (PackKey::Previous, Gauge::Scanner) => self.pack(Gauge::Fuel),
            (PackKey::Next, Gauge::Hold)
            | (PackKey::Previous, Gauge::Fuel)
            | (PackKey::Back, _) => {
                self.show_map();
                None
            }
            (PackKey::Load, gauge) => {
                if self.packed() < self.ship.get() {
                    *self.gauge_mut(gauge) += 1;
                }
                None
            }
            (PackKey::Unload, gauge) => {
                let points = self.gauge_mut(gauge);
                *points = points.saturating_sub(1);
                None
            }
            (PackKey::Launch, _) => self.launch(),
        }
    }

    fn pack(&mut self, gauge: Gauge) -> Option<Ask> {
        self.mode = Mode::Packing(gauge);
        None
    }

    /// Nothing while a point is left to place, which the panel says.
    fn launch(&self) -> Option<Ask> {
        let Draft {
            fuel,
            scanner,
            hold,
        } = self.draft;
        match Loadout::new(self.ship, fuel, scanner, hold) {
            Ok(loadout) => Some(Ask::Launch {
                target: self.cursor,
                loadout,
            }),
            Err(_) => None,
        }
    }

    fn packed(&self) -> u8 {
        self.draft.fuel + self.draft.scanner + self.draft.hold
    }

    fn gauge_mut(&mut self, gauge: Gauge) -> &mut u8 {
        match gauge {
            Gauge::Fuel => &mut self.draft.fuel,
            Gauge::Scanner => &mut self.draft.scanner,
            Gauge::Hold => &mut self.draft.hold,
        }
    }
}

impl Naming {
    /// The name as typed, or the suggested one when nothing is.
    pub(super) fn keep(&self, at: Coord) -> Ask {
        let typed = self.input.lines().join(" ");
        let name = match typed.trim() {
            "" => self.suggested.clone(),
            typed => typed.to_string(),
        };
        Ask::KeepName {
            at,
            slot: self.slot,
            name,
        }
    }
}

impl Card {
    pub(super) fn at(&self) -> Coord {
        self.find.at
    }
}
