//! Where a captain is among the pages: the page that is on, what is picked
//! on it, and what is up over it. Pure.
//!
//! Nothing here says where the ship is. The pages there are follow from the
//! captain ([`tabs`]), and what was picked is kept with the place it was
//! picked at, so a pick from the dock is forgotten the moment the ship is
//! elsewhere and no page has to be put away by hand.

use std::collections::HashMap;

use super::cards::{Deck, Wants};
use super::chart::{self, Act, Face, Offer};
use super::dock::{self, Bench, Thing, Verb, Wish};
use super::house;
use super::lay::Reach;
use super::rows::{Row, say};
use super::scene::{Place, Scene};
use super::told::{self, News, Sheet};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::base::model::{DockOrder, OutpostState};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::model::{EventOutcome, Requirement};
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::service::command::{CaptainAnswer, CaptainCommand, CaptainDone};
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ui::{count, sector_name};
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::event::{self, Lack};
use crate::app::atlas::voyage::model::{ChoiceId, Facing, HelmOrder};
use crate::app::atlas::world::{Coord, HEIGHT, WIDTH};

/// Everything a page can ask of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// For the service, as it is.
    Command(CaptainCommand),
    /// `HelmOrder::SendOut`, with the id of the trip still to draw, which
    /// takes a clock the pages do not have.
    SendOut { target: Coord },
    /// Close the atlas. The ship is where it is.
    Leave,
}

/// One of the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    Event,
    End,
    Ship,
    Fitting,
    Store,
    Crew,
    Chart,
    House,
    Log,
}

impl Tab {
    pub(super) fn title(self) -> &'static str {
        match self {
            Tab::Event => "Here",
            Tab::End => "The end",
            Tab::Ship => "Ship",
            Tab::Fitting => "Fitting",
            Tab::Store => "Store",
            Tab::Crew => "Crew",
            Tab::Chart => "Chart",
            Tab::House => "House",
            Tab::Log => "Log",
        }
    }

    pub(super) fn bench(self) -> Option<Bench> {
        match self {
            Tab::Ship => Some(Bench::Ship),
            Tab::Fitting => Some(Bench::Fitting),
            Tab::Store => Some(Bench::Store),
            Tab::Crew => Some(Bench::Crew),
            Tab::Event | Tab::End | Tab::Chart | Tab::House | Tab::Log => None,
        }
    }
}

/// The pages there are, the one to start on first. None in a fight: that is
/// another screen's.
pub(super) fn tabs(scene: &Scene<'_>) -> &'static [Tab] {
    use Tab::{Chart, Crew, End, Event, Fitting, House, Log, Ship, Store};
    match (scene.place(), scene.is_closed()) {
        (Place::Fight { .. }, _) => &[],
        (Place::Event { .. }, _) => &[Event, Ship, Fitting, Crew, House, Log],
        (Place::Dock { .. }, false) => &[Ship, Fitting, Store, Crew, Chart, House, Log],
        (Place::Dock { .. }, true) => &[End, Chart, House, Log],
        (Place::Out(_) | Place::Expedition(_) | Place::Homeward(_) | Place::Adrift(_), _) => {
            &[Chart, Ship, Fitting, Crew, House, Log]
        }
    }
}

#[derive(Default)]
pub struct Pages {
    /// The page that was picked, out of which ones. It holds for as long as
    /// those are the ones there are.
    picked: Option<(&'static [Tab], Tab)>,
    /// Where on the chart they look, and where the ship was then. A ship
    /// that has moved takes the cursor along.
    look: Option<(Coord, Coord)>,
    rows: HashMap<Tab, usize>,
    /// What was read on, and the line it goes on from. Of anything else the
    /// first line is on top.
    read: Option<(About, usize)>,
    /// The choice that is picked, of the event at this sector.
    choice: Option<(Coord, usize)>,
    pub(super) over: Option<Over>,
    pub(super) notice: Option<Said>,
    /// What to say once the order that is out has been done.
    asked: Option<String>,
}

/// Words that can be longer than their place on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum About {
    /// The picked row of a list.
    Row(Tab, usize),
    /// A sector on the chart.
    Sector(Coord),
    /// The event at a sector.
    Event(Coord),
    Sheet,
    /// The picked row of the list in a box.
    Picked(usize),
}

/// What is up over the page and takes every key.
pub(super) enum Over {
    Sheet(Sheet),
    /// With the captain it was worked out for: of another one it is not true
    /// any more, and what it asks for may be something else.
    Sure(Sure, Box<Captain>),
    Amount(Amount, Box<Captain>),
    /// Which voice to fight.
    Faces {
        row: usize,
    },
    /// What to buy of the station the ship is at.
    Counter {
        row: usize,
    },
    Cards(Deck),
}

/// Something that cannot be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sure {
    pub words: Vec<Row>,
    pub ask: Ask,
    pub done: String,
}

/// How much of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Amount {
    pub what: What,
    pub now: u32,
    pub least: u32,
    pub most: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Fuel { to: CaptainId },
    Start { at: Coord },
    Give { at: Coord },
}

impl Pages {
    /// The page that is on. `None` in a fight.
    pub(super) fn tab(&self, scene: &Scene<'_>) -> Option<Tab> {
        let tabs = tabs(scene);
        match self.picked {
            Some((of, tab)) if of == tabs => Some(tab),
            Some(_) | None => tabs.first().copied(),
        }
    }

    pub(super) fn open(&mut self, scene: &Scene<'_>, tab: Tab) {
        let tabs = tabs(scene);
        if tabs.contains(&tab) {
            self.picked = Some((tabs, tab));
        }
    }

    pub(super) fn turn(&mut self, scene: &Scene<'_>, by: isize) {
        let tabs = tabs(scene);
        let Some(on) = self.tab(scene) else {
            return;
        };
        let at = tabs.iter().position(|tab| *tab == on).unwrap_or(0) as isize;
        let next = (at + by).rem_euclid(tabs.len() as isize) as usize;
        self.picked = Some((tabs, tabs[next]));
    }

    /// Whether a fight has to wait: what led to it is still being read.
    /// Until it is put away the pages are drawn and get the keys.
    pub fn is_reading(&self) -> bool {
        self.over.is_some()
    }

    /// Whether a name is being typed: then every key is the name's.
    pub fn is_typing(&self) -> bool {
        match &self.over {
            Some(Over::Cards(deck)) => match deck.wants() {
                Wants::Typing => true,
                Wants::Reading | Wants::Waiting => false,
            },
            Some(
                Over::Sheet(..)
                | Over::Sure(..)
                | Over::Amount(..)
                | Over::Faces { .. }
                | Over::Counter { .. },
            )
            | None => false,
        }
    }

    pub(super) fn cursor(&self, scene: &Scene<'_>) -> Coord {
        match self.look {
            Some((ship, cursor)) if ship == scene.at() => cursor,
            Some(_) | None => scene.at(),
        }
    }

    pub(super) fn look_at(&mut self, scene: &Scene<'_>, at: Coord) {
        self.look = Some((scene.at(), at));
    }

    pub(super) fn move_cursor(&mut self, scene: &Scene<'_>, columns: i32, rows: i32) {
        let along =
            |from: u8, by: i32, size: u8| (i32::from(from) + by).clamp(0, i32::from(size) - 1);
        let at = self.cursor(scene);
        let to = Coord::new(along(at.x(), columns, WIDTH), along(at.y(), rows, HEIGHT));
        if let Some(to) = to {
            self.look_at(scene, to);
        }
    }

    /// The row that is picked on a page with `total` of them.
    pub(super) fn row(&self, tab: Tab, total: usize) -> usize {
        let row = self.rows.get(&tab).copied().unwrap_or(0);
        row.min(total.saturating_sub(1))
    }

    pub(super) fn pick_row(&mut self, tab: Tab, row: usize) {
        self.rows.insert(tab, row);
    }

    pub(super) fn step_row(&mut self, tab: Tab, total: usize, by: isize) {
        let row = self.row(tab, total);
        let last = total.saturating_sub(1);
        self.pick_row(tab, row.saturating_add_signed(by).min(last));
    }

    /// The first line to show.
    pub(super) fn read_from(&self, about: About) -> usize {
        match self.read {
            Some((read, line)) if read == about => line,
            Some(_) | None => 0,
        }
    }

    /// Read on by whole pages, back for less than none, as far as `reach`
    /// says there is anything.
    pub(super) fn read_on(&mut self, about: About, reach: Reach, pages: isize) {
        let from = self.read_from(about).min(reach.last);
        let step = pages.saturating_mul(reach.page as isize);
        self.read = Some((about, from.saturating_add_signed(step).min(reach.last)));
    }

    /// The choice that is picked, once one is. Nothing is at first, so an
    /// Enter that was meant for the jump does not settle the event.
    pub(super) fn choice(&self, scene: &Scene<'_>) -> Option<usize> {
        match self.choice {
            Some((at, row)) if at == scene.at() => Some(row),
            Some(_) | None => None,
        }
    }

    pub(super) fn pick_choice(&mut self, scene: &Scene<'_>, row: usize) {
        self.choice = Some((scene.at(), row));
    }

    pub(super) fn say(&mut self, tone: Tone, words: impl Into<String>) {
        self.notice = Some(said(tone, words));
    }
}

/// A choice of an event, and what this ship is short of for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Choosable {
    pub id: ChoiceId,
    pub label: &'static str,
    pub needs: Option<Requirement>,
    /// The ways it can turn out.
    pub outcomes: &'static [EventOutcome],
    /// What stands in its way.
    pub lack: Option<Lack>,
}

/// The choices of the event the ship is in, the safe one last.
pub(super) fn choices(scene: &Scene<'_>) -> Vec<Choosable> {
    let Place::Event { voyage, event } = scene.place() else {
        return Vec::new();
    };
    let spec = event.spec();
    let bold = (0..).zip(spec.bold).map(|(number, choice)| Choosable {
        id: ChoiceId::Bold(number),
        label: choice.label,
        needs: choice.needs,
        outcomes: choice.outcomes,
        lack: event::lack(choice, scene.ship(), &voyage.cargo),
    });
    bold.chain(std::iter::once(Choosable {
        id: ChoiceId::Safe,
        label: spec.safe.label,
        needs: None,
        outcomes: spec.safe.outcomes,
        lack: None,
    }))
    .collect()
}

// What the keys come to

impl Pages {
    /// Do what a row of a bench is for, or be rid of it.
    pub(super) fn use_thing(
        &mut self,
        scene: &Scene<'_>,
        thing: &Thing,
        verb: Verb,
    ) -> Option<Ask> {
        if let (Thing::Hunt(hunt), Verb::Use) = (thing, verb) {
            self.show_on_chart(scene, hunt.at);
            return None;
        }
        let Some(wish) = thing.wish(verb) else {
            let words = match thing {
                Thing::Hand(_) => "Where they stand is for the fight. x lets them go.",
                Thing::FreeGunSlot | Thing::FreePartSlot => "Pick something loose to fit here.",
                Thing::FreeBerth => "Hire somebody in a store.",
                Thing::Stored(_) => {
                    "The locker is at a base. Out here you fit what is in the hold."
                }
                Thing::Loose { .. } => "It can be sold once the ship docks.",
                Thing::Hunt(_) => "Enter shows it on the chart.",
                Thing::Launch { .. }
                | Thing::Repair
                | Thing::Refuel
                | Thing::Heal
                | Thing::Reactor
                | Thing::System(_)
                | Thing::Design(_)
                | Thing::Gun { .. }
                | Thing::Part { .. }
                | Thing::Spare { .. }
                | Thing::Ware { .. } => "Only a spare can be sold: take it out first.",
            };
            self.say(Tone::Plain, words);
            return None;
        };
        let (refusal, command) = match wish {
            Wish::Dock(order) => (
                (scene.try_dock(order).err()).map(|refusal| dock::refused(scene, order, refusal)),
                CaptainCommand::Dock(order),
            ),
            Wish::Helm(order) => (
                scene.try_helm(order).err().map(words::helm_refused),
                CaptainCommand::Helm(order),
            ),
        };
        if let Some(refusal) = refusal {
            self.say(Tone::Bad, refusal);
            return None;
        }
        let ask = Ask::Command(command);
        let done = thing.done(scene, verb);
        let is_sure = match (thing, verb) {
            (Thing::Hand(hand), Verb::Shed) => format!(
                "Let {} go? They take what they learned with them.",
                hand.name.0
            ),
            (Thing::Spare { item, .. }, Verb::Shed) => format!(
                "Sell the {} for {} salvage?",
                words::item_name(*item),
                crate::app::atlas::base::dock::sells_for(*item).0
            ),
            (_, Verb::Use | Verb::Shed) => {
                self.asked = Some(done);
                return Some(ask);
            }
        };
        self.over = Some(Over::Sure(
            Sure {
                words: vec![say(Tone::Plain, is_sure)],
                ask,
                done,
            },
            Box::new(scene.captain.clone()),
        ));
        None
    }

    /// Something the chart offers, by its key.
    pub(super) fn press_act(&mut self, scene: &Scene<'_>, key: char) -> Option<Ask> {
        let cursor = self.cursor(scene);
        let offer = chart::offers(scene, cursor)
            .into_iter()
            .find(|offer| offer.act.key() == key);
        self.take_offer(scene, cursor, offer)
    }

    pub(super) fn press_main(&mut self, scene: &Scene<'_>) -> Option<Ask> {
        let cursor = self.cursor(scene);
        self.take_offer(scene, cursor, chart::main_offer(scene, cursor))
    }

    fn take_offer(
        &mut self,
        scene: &Scene<'_>,
        cursor: Coord,
        offer: Option<Offer>,
    ) -> Option<Ask> {
        let Some(offer) = offer else {
            self.say(Tone::Faint, "That does nothing here.");
            return None;
        };
        if let Some(refused) = offer.refused {
            self.say(Tone::Bad, refused);
            return None;
        }
        let helm = |order| Some(Ask::Command(CaptainCommand::Helm(order)));
        match offer.act {
            Act::Launch => helm(HelmOrder::Launch { from: cursor }),
            Act::Jump => helm(HelmOrder::Jump { to: cursor }),
            Act::Dock => helm(HelmOrder::Dock),
            Act::Hold => helm(HelmOrder::Hold),
            Act::Unlock => helm(HelmOrder::OpenLock),
            Act::Scan | Act::Search => helm(HelmOrder::Scan { at: cursor }),
            Act::Defend => {
                let siege = scene.siege(scene.at())?;
                helm(HelmOrder::Defend { siege: siege.id })
            }
            Act::Face => {
                let faces = chart::faces(scene);
                let row = faces.iter().position(|face| face.refused.is_none());
                self.read = None;
                self.over = Some(Over::Faces {
                    row: row.unwrap_or(0),
                });
                None
            }
            Act::Trade => {
                self.read = None;
                self.over = Some(Over::Counter { row: 0 });
                None
            }
            Act::PassFuel => {
                let (to, at) = chart::stranded(scene)?;
                let most = u32::from(chart::fuel_to_spare(scene));
                let enough = scene.way_home(at).map_or(1, |way| u32::from(way.jumps));
                self.over = Some(Over::Amount(
                    Amount {
                        what: What::Fuel { to },
                        now: enough.clamp(1, most),
                        least: 1,
                        most,
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
            Act::SendOut => {
                self.over = Some(Over::Sure(
                    Sure {
                        words: vec![
                            say(
                                Tone::Plain,
                                format!("Send the ship to {} without you?", sector_name(cursor)),
                            ),
                            Row::Pair(
                                said(Tone::Plain, offer.words),
                                said(Tone::Plain, offer.cost),
                            ),
                            say(
                                Tone::Faint,
                                "The crew fights for itself and turns back when it is losing. It cannot be called back, and until it lands there is no ship to fly.",
                            ),
                        ],
                        ask: Ask::SendOut { target: cursor },
                        done: String::new(),
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
            Act::TakeShip => {
                self.asked = Some(format!("The ship is at {} now.", words::base_name(cursor)));
                Some(Ask::Command(CaptainCommand::Dock(DockOrder::MoveTo {
                    base: cursor,
                })))
            }
            Act::Start | Act::Give => {
                let bank = scene.captain.bank.0;
                let (what, least, state) = match scene.outpost(cursor) {
                    Some(state) => (What::Give { at: cursor }, 1, state),
                    None => (
                        What::Start { at: cursor },
                        outpost::FIRST_STONE.0,
                        OutpostState::Rising { paid: Salvage(0) },
                    ),
                };
                let left = outpost::to_go(scene.map(), cursor, state)?.0;
                let most = bank.min(left).max(least);
                self.over = Some(Over::Amount(
                    Amount {
                        what,
                        now: most,
                        least,
                        most,
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
            Act::Finds => {
                self.open_cards(scene, cursor);
                None
            }
            Act::HandOver => {
                self.over = Some(Over::Sure(
                    Sure {
                        words: vec![
                            say(Tone::Plain, "Let the ship fly home by itself?"),
                            Row::Pair(said(Tone::Plain, "it takes"), said(Tone::Plain, offer.cost)),
                            say(
                                Tone::Faint,
                                "It is safe and the cargo comes with it, but you cannot take the helm back before it lands.",
                            ),
                        ],
                        ask: Ask::Command(CaptainCommand::Helm(HelmOrder::HandOver)),
                        done: String::new(),
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
            Act::Tow => {
                self.over = Some(Over::Sure(
                    Sure {
                        words: vec![
                            say(Tone::Plain, "Have the ship towed home?"),
                            Row::Pair(said(Tone::Plain, "the tow"), said(Tone::Plain, offer.cost)),
                            say(Tone::Faint, "Until it is home there is no ship to fly."),
                        ],
                        ask: Ask::Command(CaptainCommand::Helm(HelmOrder::TowHome)),
                        done: String::new(),
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
            Act::Abandon => {
                self.over = Some(Over::Sure(
                    Sure {
                        words: vec![say(
                            Tone::Plain,
                            format!(
                                "Give up {} and be home now?",
                                match offer.cost.as_str() {
                                    "nothing" => "the empty hold",
                                    cargo => cargo,
                                }
                            ),
                        )],
                        ask: Ask::Command(CaptainCommand::Helm(HelmOrder::AbandonCargo)),
                        done: String::new(),
                    },
                    Box::new(scene.captain.clone()),
                ));
                None
            }
        }
    }

    pub(super) fn open_cards(&mut self, scene: &Scene<'_>, at: Coord) {
        self.over = Deck::of(scene, at).map(Over::Cards);
    }

    /// Settle the event by the choice that is picked.
    pub(super) fn choose(&mut self, scene: &Scene<'_>) -> Option<Ask> {
        let Some(row) = self.choice(scene) else {
            self.pick_choice(scene, 0);
            return None;
        };
        let choices = choices(scene);
        let choice = choices.get(row)?;
        match choice.lack {
            None => Some(Ask::Command(CaptainCommand::Helm(HelmOrder::Choose(
                choice.id,
            )))),
            Some(lack) => {
                self.say(Tone::Bad, format!("That one {}.", words::lacks(lack)));
                None
            }
        }
    }

    pub(super) fn face(&mut self, face: &Face) -> Option<Ask> {
        match &face.refused {
            Some(refused) => {
                let words = format!("{}: {refused}.", words::opening(&face.name));
                self.say(Tone::Bad, words);
                None
            }
            None => {
                self.over = None;
                let facing: Facing = face.facing;
                Some(Ask::Command(CaptainCommand::Helm(HelmOrder::Face(facing))))
            }
        }
    }

    /// Buy something off the counter, which is put away with it.
    pub(super) fn buy(&mut self, scene: &Scene<'_>, kept: &Kept) -> Option<Ask> {
        let order = HelmOrder::Buy { item: kept.item };
        match scene.try_helm(order) {
            Err(refusal) => {
                self.say(Tone::Bad, words::helm_refused(refusal));
                None
            }
            Ok(()) => {
                self.over = None;
                Some(Ask::Command(CaptainCommand::Helm(order)))
            }
        }
    }

    /// Why what is up is true no more, in words: another session of theirs,
    /// or the clock, has changed the ship it asks about, or the dark or the
    /// end of the atlas has shut the counter.
    pub(super) fn out_of_date(&self, scene: &Scene<'_>) -> Option<&'static str> {
        match &self.over {
            Some(Over::Sure(_, of) | Over::Amount(_, of)) => {
                (**of != *scene.captain).then_some("Your ship has changed since. Look again.")
            }
            Some(Over::Counter { .. }) => {
                scene.counter().is_none().then_some("The counter is shut.")
            }
            Some(Over::Sheet(_) | Over::Faces { .. } | Over::Cards(_)) | None => None,
        }
    }

    /// Yes to whatever is asked.
    pub(super) fn agree(&mut self, sure: Sure) -> Ask {
        self.over = None;
        self.asked = Some(sure.done).filter(|done| !done.is_empty());
        sure.ask
    }

    pub(super) fn pay(&mut self, amount: Amount) -> Ask {
        self.over = None;
        Ask::Command(match amount.what {
            What::Fuel { to } => CaptainCommand::PassFuel {
                to,
                fuel: Fuel(u8::try_from(amount.now).unwrap_or(u8::MAX)),
            },
            What::Start { at } => CaptainCommand::StartOutpost {
                at,
                salvage: Salvage(amount.now),
            },
            What::Give { at } => CaptainCommand::GiveOutpost {
                at,
                salvage: Salvage(amount.now),
            },
        })
    }

    /// The oldest report nobody has read.
    pub(super) fn read_report(&mut self, scene: &Scene<'_>) -> Option<Ask> {
        match scene.reports.first() {
            Some(report) => Some(Ask::Command(CaptainCommand::ReadReport {
                id: report.flown.id,
            })),
            None => {
                self.say(
                    Tone::Faint,
                    "No expedition has come back since you read the last report.",
                );
                None
            }
        }
    }

    /// Show a sector on the chart, where there is one to turn to.
    pub(super) fn show_on_chart(&mut self, scene: &Scene<'_>, at: Coord) {
        match tabs(scene).contains(&Tab::Chart) {
            true => {
                self.look_at(scene, at);
                self.open(scene, Tab::Chart);
            }
            false => self.say(Tone::Plain, "First deal with what is here."),
        }
    }
}

pub(super) fn bench_things(scene: &Scene<'_>, tab: Tab) -> Vec<Thing> {
    match tab.bench() {
        Some(bench) => dock::things(scene, bench),
        None => Vec::new(),
    }
}

/// What the words beside or under the page's list are about.
pub(super) fn about(pages: &Pages, scene: &Scene<'_>, tab: Tab) -> About {
    match tab {
        Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew | Tab::House | Tab::Log | Tab::End => {
            About::Row(tab, pages.row(tab, row_count(scene, tab)))
        }
        Tab::Chart => About::Sector(pages.cursor(scene)),
        Tab::Event => About::Event(scene.at()),
    }
}

/// How many rows a page has to pick from or to scroll over.
pub(super) fn row_count(scene: &Scene<'_>, tab: Tab) -> usize {
    match tab {
        Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew => bench_things(scene, tab).len(),
        Tab::House => house::affairs(scene).len(),
        Tab::Log => scene.house.log.len(),
        Tab::End => scene.house.last_page.len(),
        Tab::Event | Tab::Chart => 0,
    }
}

// What the game answers

impl Pages {
    /// The answer to an [`Ask::Command`]. `before` is the captain as they
    /// were when it was asked, `scene` is after it.
    pub fn answered(&mut self, answer: &CaptainAnswer, before: &Captain, scene: &Scene<'_>) {
        let asked = self.asked.take();
        self.read = None;
        match answer {
            CaptainAnswer::Done(done) => self.done(done, asked, before, scene),
            CaptainAnswer::Refused(refusal) => {
                self.take_back_name();
                self.say(Tone::Bad, words::refused(*refusal));
            }
            CaptainAnswer::Failed => {
                self.take_back_name();
                self.say(
                    Tone::Bad,
                    "The atlas did not answer. Look again before you try it twice.",
                );
            }
        }
    }

    fn take_back_name(&mut self) {
        if let Some(Over::Cards(deck)) = &mut self.over {
            deck.not_named();
        }
    }

    fn done(
        &mut self,
        done: &CaptainDone,
        asked: Option<String>,
        before: &Captain,
        scene: &Scene<'_>,
    ) {
        match done {
            CaptainDone::Helm { told, heard } => match told::helm(told, heard, before, scene) {
                News::Line(line) => self.notice = Some(line),
                News::Sheet(sheet) => self.over = Some(Over::Sheet(sheet)),
                News::Nothing => {}
            },
            CaptainDone::Dock(_) => {
                self.say(Tone::Good, asked.unwrap_or_else(|| "Done.".to_string()));
            }
            CaptainDone::OutpostPaid { at, taken, state } => {
                let base = words::opening(&words::base_name(*at));
                let paid = format!("{} salvage given.", taken.0);
                self.say(
                    Tone::Good,
                    match (state, outpost::to_go(scene.map(), *at, *state)) {
                        (OutpostState::Standing { level, .. }, next) => {
                            let level = words::level_name(*level);
                            match next {
                                Some(next) => format!(
                                    "{paid} {base} is a {level}, {} to the next level.",
                                    next.0
                                ),
                                None => format!("{paid} {base} is a {level}, all it can be."),
                            }
                        }
                        (OutpostState::Rising { .. } | OutpostState::Fallen { .. }, next) => {
                            format!(
                                "{paid} {base} needs {} more.",
                                next.map_or(0, |next| next.0)
                            )
                        }
                    },
                );
            }
            CaptainDone::Named { at, slot, name } => {
                self.say(Tone::Good, format!("{} is on the map.", name.as_str()));
                if let Some(Over::Cards(deck)) = &mut self.over {
                    deck.named(*at, *slot, name);
                }
            }
            CaptainDone::ReportRead(report) => {
                let mut sheet = told::expedition(report, scene);
                let left = scene
                    .reports
                    .iter()
                    .filter(|other| other.flown.id != report.flown.id)
                    .count();
                if left > 0 {
                    let left = u32::try_from(left).unwrap_or(u32::MAX);
                    sheet.rows.push(say(
                        Tone::Faint,
                        format!("{} more to read: o.", count(left, "report", "reports")),
                    ));
                }
                self.over = Some(Over::Sheet(sheet));
            }
        }
    }

    /// The captain came back different without an order of this page: say
    /// what the clock or somebody else did.
    pub fn looked_again(&mut self, before: &Captain, scene: &Scene<'_>) {
        if let Some(line) = told::meanwhile(before, scene) {
            self.notice = Some(line);
        }
    }
}
