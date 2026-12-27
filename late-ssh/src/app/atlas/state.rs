//! The helm: one player's hand on the atlas. Where the cursor is, how the
//! ship is being packed, and what is up: the map, the packing, or a find's
//! card. Pure, and owned by the session. It never does anything about the
//! game: a key that wants something of it comes back as an [`Ask`]
//! (`input.rs`).

use chrono::NaiveDate;
use ratatui_textarea::{TextArea, WrapMode};

use super::card_ui::{CardView, Place, Plate};
use super::expedition::{Loadout, ShipPoints};
use super::picture::{self, Picture};
use super::ui::{Draft, Gauge, Hint};
use super::world::{Coord, HEIGHT, HOME, SUGGESTED_NAME_MAX, Site, SiteSlot, WIDTH};
use crate::app::common::composer::new_themed_textarea;
use crate::app::common::text_layout;

/// What the player asks of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Launch {
        target: Coord,
        loadout: Loadout,
    },
    /// The next ship that is back and not looked at yet.
    OpenLanded,
    /// The cards of what was found in the sector.
    ShowFinds {
        at: Coord,
    },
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
    /// `None` once the account is gone.
    pub finder: Option<String>,
    pub found_on: NaiveDate,
    pub name: FindName,
}

/// What a find is called, to the player who looks at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindName {
    Named(String),
    /// Somebody else's to name, and not named yet.
    Unnamed,
    /// The player's own to name, in this slot of its sector.
    Yours(SiteSlot),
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
    Cards(Deck),
}

/// The cards that are up together: a sector's finds, or a trip's.
pub(super) struct Deck {
    /// At least one.
    cards: Vec<Card>,
    /// The one on top, always one of them.
    open: usize,
}

pub(super) struct Card {
    pub(super) at: Coord,
    site: Site,
    finder: Option<String>,
    found_on: NaiveDate,
    /// Drawn once, when the card opens.
    picture: Picture,
    pub(super) name: CardName,
}

pub(super) enum CardName {
    Kept(String),
    Unnamed,
    Naming(Naming),
}

/// The player's own find, before it has a name.
pub(super) struct Naming {
    slot: SiteSlot,
    pub(super) input: TextArea<'static>,
    suggested: String,
    pub(super) stage: Stage,
}

pub(super) enum Stage {
    Typing,
    /// This name is asked for and not answered yet: nothing is typed and
    /// nothing is sent until it is.
    Sent(String),
}

/// Which way to turn the cards.
#[derive(Clone, Copy)]
pub(super) enum Turn {
    Next,
    Previous,
}

/// What a key does on the map.
#[derive(Clone, Copy)]
pub(super) enum MapKey {
    Move { columns: i32, rows: i32 },
    PackFirst,
    PackLast,
    Launch,
    OpenLanded,
    ShowFinds,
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
    OpenLanded,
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
            Mode::Map | Mode::Cards(_) => None,
        }
    }

    /// The card that is up, with `keys` under it.
    pub fn card<'a>(&'a self, keys: &'a [Hint]) -> Option<CardView<'a>> {
        match &self.mode {
            Mode::Map | Mode::Packing(_) => None,
            Mode::Cards(deck) => Some(deck.view(keys)),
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

    /// Put up the cards of `first` and `rest`, `first` on top.
    pub fn show_finds(&mut self, first: CardFind, rest: Vec<CardFind>) {
        self.mode = Mode::Cards(Deck {
            cards: std::iter::once(first).chain(rest).map(Card::new).collect(),
            open: 0,
        });
    }

    /// The find in `slot` of `at` has its name: if its card is still up, it
    /// carries it from now on.
    pub fn name_kept(&mut self, at: Coord, slot: SiteSlot, name: String) {
        match &mut self.mode {
            Mode::Map | Mode::Packing(_) => {}
            Mode::Cards(deck) => {
                for card in &mut deck.cards {
                    if card.at == at && card.name.is_wanted_for(slot) {
                        card.name = CardName::Kept(name.clone());
                    }
                }
            }
        }
    }

    /// The name that was sent did not land: back to typing, with what was
    /// typed still there.
    pub fn name_refused(&mut self) {
        match &mut self.mode {
            Mode::Map | Mode::Packing(_) => {}
            Mode::Cards(deck) => match &mut deck.open_mut().name {
                CardName::Kept(_) | CardName::Unnamed => {}
                CardName::Naming(naming) => naming.stage = Stage::Typing,
            },
        }
    }

    /// The ship is away, so the packing is done with.
    pub fn launched(&mut self) {
        match self.mode {
            Mode::Packing(_) => self.show_map(),
            Mode::Map | Mode::Cards(_) => {}
        }
    }

    pub(super) fn show_map(&mut self) {
        self.mode = Mode::Map;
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
            MapKey::ShowFinds => Some(Ask::ShowFinds { at }),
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
            (PackKey::OpenLanded, _) => Some(Ask::OpenLanded),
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

impl Deck {
    pub(super) fn several(&self) -> bool {
        self.cards.len() > 1
    }

    pub(super) fn open(&self) -> &Card {
        &self.cards[self.open]
    }

    pub(super) fn open_mut(&mut self) -> &mut Card {
        &mut self.cards[self.open]
    }

    /// The card after or before the open one, round the ends.
    pub(super) fn turn(&mut self, turn: Turn) {
        let step = match turn {
            Turn::Next => 1,
            Turn::Previous => self.cards.len() - 1,
        };
        self.open = (self.open + step) % self.cards.len();
    }

    fn view<'a>(&'a self, keys: &'a [Hint]) -> CardView<'a> {
        let card = self.open();
        CardView {
            picture: &card.picture,
            site: card.site,
            at: card.at,
            plate: match &card.name {
                CardName::Kept(name) => Plate::Named(name),
                CardName::Unnamed => Plate::Unnamed,
                CardName::Naming(naming) => match &naming.stage {
                    Stage::Typing => Plate::Naming {
                        input: &naming.input,
                        suggested: &naming.suggested,
                    },
                    Stage::Sent(name) => Plate::Sent(name),
                },
            },
            finder: card.finder.as_deref(),
            found_on: card.found_on,
            place: Place {
                number: self.open + 1,
                total: self.cards.len(),
            },
            keys,
        }
    }
}

impl Card {
    fn new(find: CardFind) -> Card {
        let CardFind {
            at,
            site,
            finder,
            found_on,
            name,
        } = find;
        Card {
            at,
            site,
            finder,
            found_on,
            picture: picture::draw(site.kind, site.seed),
            name: match name {
                FindName::Named(name) => CardName::Kept(name),
                FindName::Unnamed => CardName::Unnamed,
                FindName::Yours(slot) => CardName::Naming(Naming {
                    slot,
                    input: new_themed_textarea("", WrapMode::None, true),
                    suggested: site.suggested_name(),
                    stage: Stage::Typing,
                }),
            },
        }
    }
}

impl CardName {
    fn is_wanted_for(&self, wanted: SiteSlot) -> bool {
        match self {
            CardName::Kept(_) | CardName::Unnamed => false,
            CardName::Naming(naming) => naming.slot == wanted,
        }
    }
}

impl Naming {
    /// What is typed fits the plate, and every character of it shows.
    pub(super) fn fits(&self) -> bool {
        let typed = self.input.lines().join(" ");
        text_layout::width(&typed) <= SUGGESTED_NAME_MAX
            && typed.chars().all(|ch| text_layout::char_width(ch) > 0)
    }

    /// Send the name as typed, or the suggested one when nothing is.
    pub(super) fn send(&mut self, at: Coord) -> Ask {
        let typed = self.input.lines().join(" ");
        let name = match typed.trim() {
            "" => self.suggested.clone(),
            typed => typed.to_string(),
        };
        self.stage = Stage::Sent(name.clone());
        Ask::KeepName {
            at,
            slot: self.slot,
            name,
        }
    }
}
