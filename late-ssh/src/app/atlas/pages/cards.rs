//! The cards of what was found in a sector, one up at a time, and the
//! naming of the captain's own. The card itself is `card_ui.rs`'s.

use chrono::NaiveDate;
use ratatui_textarea::{TextArea, WrapMode};

use super::scene::Scene;
use super::state::Ask;
use crate::app::atlas::card_ui::{CardView, Place, Plate};
use crate::app::atlas::name::{BadName, SiteName};
use crate::app::atlas::picture::{self, Picture};
use crate::app::atlas::records::FindRecord;
use crate::app::atlas::service::command::CaptainCommand;
use crate::app::atlas::ui::Hint;
use crate::app::atlas::world::{Coord, SUGGESTED_NAME_MAX, Site, SiteSlot};
use crate::app::common::composer::new_themed_textarea;
use crate::app::common::text_layout;

pub(super) struct Deck {
    at: Coord,
    /// At least one.
    cards: Vec<Card>,
    open: usize,
}

struct Card {
    slot: SiteSlot,
    /// Drawn once, here: it is too slow for a frame.
    picture: Picture,
    site: Site,
    finder: Option<String>,
    found_on: NaiveDate,
    web_path: String,
    name: CardName,
}

enum CardName {
    Kept(String),
    /// Its finder has yet to name it, and is somebody else.
    Unnamed,
    Typing {
        input: TextArea<'static>,
        suggested: String,
    },
    /// Asked for and not answered yet. The input comes back if it is
    /// refused.
    Sent {
        name: SiteName,
        input: TextArea<'static>,
        suggested: String,
    },
}

/// What the open card wants of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wants {
    /// Nothing: it is there to be read.
    Reading,
    Typing,
    /// A name is on its way.
    Waiting,
}

impl Deck {
    /// The finds of a sector, starting with the first the captain can name.
    /// `None` where nobody has found anything.
    pub(super) fn of(scene: &Scene<'_>, at: Coord) -> Option<Deck> {
        let finds = scene.finds(at);
        if finds.is_empty() {
            return None;
        }
        let open = finds
            .iter()
            .position(|find| find.name.is_none() && scene.is_mine(find));
        Some(Deck {
            at,
            cards: finds.iter().map(|find| Card::new(scene, find)).collect(),
            open: open.unwrap_or(0),
        })
    }

    pub(super) fn several(&self) -> bool {
        self.cards.len() > 1
    }

    pub(super) fn turn(&mut self, by: isize) {
        let total = self.cards.len() as isize;
        self.open = (self.open as isize + by).rem_euclid(total) as usize;
    }

    pub(super) fn wants(&self) -> Wants {
        match &self.cards[self.open].name {
            CardName::Kept(_) | CardName::Unnamed => Wants::Reading,
            CardName::Typing { .. } => Wants::Typing,
            CardName::Sent { .. } => Wants::Waiting,
        }
    }

    pub(super) fn input(&mut self) -> Option<&mut TextArea<'static>> {
        match &mut self.cards[self.open].name {
            CardName::Typing { input, .. } => Some(input),
            CardName::Kept(_) | CardName::Unnamed | CardName::Sent { .. } => None,
        }
    }

    /// Send the name as typed, or the suggested one when nothing is.
    /// `None` on a card with nothing to send.
    pub(super) fn send(&mut self) -> Option<Result<Ask, BadName>> {
        let card = &mut self.cards[self.open];
        let CardName::Typing { input, suggested } = &card.name else {
            return None;
        };
        let typed = input.lines().join(" ");
        let words = match typed.trim() {
            "" => suggested.as_str(),
            typed => typed,
        };
        let name = match SiteName::parse(words) {
            Ok(name) => name,
            Err(why) => return Some(Err(why)),
        };
        card.name = CardName::Sent {
            name: name.clone(),
            input: input.clone(),
            suggested: suggested.clone(),
        };
        Some(Ok(Ask::Command(CaptainCommand::Name {
            at: self.at,
            slot: card.slot,
            name,
        })))
    }

    /// A name is on the map.
    pub(super) fn named(&mut self, at: Coord, slot: SiteSlot, name: &SiteName) {
        if at != self.at {
            return;
        }
        for card in self.cards.iter_mut().filter(|card| card.slot == slot) {
            card.name = CardName::Kept(name.as_str().to_string());
        }
    }

    /// A name was not taken: whatever was sent can be typed again.
    pub(super) fn not_named(&mut self) {
        for card in &mut self.cards {
            if let CardName::Sent {
                input, suggested, ..
            } = &card.name
            {
                card.name = CardName::Typing {
                    input: input.clone(),
                    suggested: suggested.clone(),
                };
            }
        }
    }

    /// `web_url` is the site's own address, with no slash at its end.
    pub(super) fn view<'a>(&'a self, web_url: &str, keys: &'a [Hint]) -> CardView<'a> {
        let card = &self.cards[self.open];
        CardView {
            picture: &card.picture,
            site: card.site,
            at: self.at,
            plate: match &card.name {
                CardName::Kept(name) => Plate::Named {
                    name,
                    address: format!("{web_url}{}", card.web_path),
                },
                CardName::Unnamed => Plate::Unnamed,
                CardName::Typing { input, suggested } => Plate::Naming { input, suggested },
                CardName::Sent { name, .. } => Plate::Sent(name.as_str()),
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
    fn new(scene: &Scene<'_>, find: &FindRecord) -> Card {
        Card {
            slot: find.slot,
            picture: picture::draw(find.site.kind, find.site.seed),
            site: find.site,
            finder: find.finder.as_ref().map(|finder| finder.username.clone()),
            found_on: find.found_at.date_naive(),
            web_path: find.web_path.clone(),
            name: match (&find.name, scene.is_mine(find)) {
                (Some(name), _) => CardName::Kept(name.as_str().to_string()),
                (None, false) => CardName::Unnamed,
                (None, true) => CardName::Typing {
                    input: new_themed_textarea("", WrapMode::None, true),
                    suggested: find.site.suggested_name(),
                },
            },
        }
    }
}

/// What is typed fits the plate, and every character of it shows. The field
/// counts characters and the plate columns.
pub(super) fn fits(input: &TextArea<'static>) -> bool {
    let typed = input.lines().join(" ");
    text_layout::width(&typed) <= SUGGESTED_NAME_MAX
        && typed.chars().all(|ch| text_layout::char_width(ch) > 0)
}
