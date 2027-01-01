//! What there is to do at a base, a row each: which order a row is, what it
//! costs, and what the ship would be after it. Pure.
//!
//! What a change is worth is measured, not told from a table: the ship as
//! it is and as it would be are each put into a fight by the fight's own
//! rules and read off there ([`Readout`]). So a second shield level that the
//! reactor cannot feed shows as nothing gained.

use super::chart;
use super::rows::{Row, say};
use super::scene::{Place, Scene, jumps};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::base::model::{DockOrder, DockRefusal, Good, Ware, WareSlot};
use crate::app::atlas::base::{dock, store, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{Hold, HullSpec};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightSetup};
use crate::app::atlas::fight::sight;
use crate::app::atlas::fight::view::{FoeSight, GunCharge};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{CrewMember, Item, Mastery, Ship, Skills, SystemLevels};
use crate::app::atlas::ui::{count, sector_name};
use crate::app::atlas::unit::{Health, Level, Percent};
use crate::app::atlas::voyage::hunt::Hunt;
use crate::app::atlas::voyage::model::HelmOrder;
use crate::app::atlas::world::Coord;

/// One of the lists of a base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bench {
    Ship,
    Fitting,
    Store,
    Crew,
}

/// A row of one of the lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Thing {
    Launch {
        from: Coord,
    },
    Repair,
    Refuel,
    Heal,
    Hunt(Hunt),
    Reactor,
    System(System),
    /// A hull of theirs they are not flying.
    Design(HullId),
    Gun {
        slot: u8,
        gun: GunId,
    },
    FreeGunSlot,
    Part {
        slot: u8,
        part: PartId,
    },
    FreePartSlot,
    Spare {
        locker: u8,
        item: Item,
    },
    /// In the locker while the ship is out: every base has it, no ship does.
    Stored(Item),
    /// In the hold of a trip, by its place there.
    Loose {
        place: u8,
        item: Item,
    },
    Ware {
        slot: WareSlot,
        ware: Ware,
    },
    Hand(CrewMember),
    FreeBerth,
}

/// The heading a row stands under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Ready,
    Hunts,
    Build,
    Designs,
    Guns,
    Parts,
    Locker,
    Hold,
    Shelf,
    Crew,
}

/// Which of the two keys of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verb {
    /// What the row is for.
    Use,
    /// Be rid of it.
    Shed,
}

/// What a row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wish {
    Dock(DockOrder),
    Helm(HelmOrder),
}

impl Group {
    pub(super) fn title(self) -> &'static str {
        match self {
            Group::Ready => "Make ready",
            Group::Hunts => "Hunts of the day",
            Group::Build => "Build",
            Group::Designs => "Your other hulls",
            Group::Guns => "Guns",
            Group::Parts => "Parts",
            Group::Locker => "Locker",
            Group::Hold => "In the hold",
            Group::Shelf => "In store today",
            Group::Crew => "Aboard",
        }
    }
}

impl Thing {
    pub(super) fn group(&self) -> Group {
        match self {
            Thing::Launch { .. } | Thing::Repair | Thing::Refuel | Thing::Heal => Group::Ready,
            Thing::Hunt(_) => Group::Hunts,
            Thing::Reactor | Thing::System(_) => Group::Build,
            Thing::Design(_) => Group::Designs,
            Thing::Gun { .. } | Thing::FreeGunSlot => Group::Guns,
            Thing::Part { .. } | Thing::FreePartSlot => Group::Parts,
            Thing::Spare { .. } | Thing::Stored(_) => Group::Locker,
            Thing::Loose { .. } => Group::Hold,
            Thing::Ware { .. } => Group::Shelf,
            Thing::Hand(_) | Thing::FreeBerth => Group::Crew,
        }
    }

    pub(super) fn wish(&self, verb: Verb) -> Option<Wish> {
        let order = match (self, verb) {
            (Thing::Launch { from }, Verb::Use) => {
                return Some(Wish::Helm(HelmOrder::Launch { from: *from }));
            }
            (Thing::Repair, Verb::Use) => DockOrder::Repair,
            (Thing::Refuel, Verb::Use) => DockOrder::Refuel,
            (Thing::Heal, Verb::Use) => DockOrder::Heal,
            (Thing::Reactor, Verb::Use) => DockOrder::UpgradeReactor,
            (Thing::System(system), Verb::Use) => DockOrder::UpgradeSystem(*system),
            (Thing::Design(design), Verb::Use) => DockOrder::SwitchDesign(*design),
            (Thing::Gun { slot, .. }, Verb::Use) => DockOrder::TakeOutGun { slot: *slot },
            (Thing::Part { slot, .. }, Verb::Use) => DockOrder::TakeOutPart { slot: *slot },
            (Thing::Spare { locker, .. }, Verb::Use) => DockOrder::Fit { locker: *locker },
            // On a trip the order counts through the hold.
            (Thing::Loose { place, .. }, Verb::Use) => DockOrder::Fit { locker: *place },
            (Thing::Spare { locker, .. }, Verb::Shed) => DockOrder::SellSpare { locker: *locker },
            (Thing::Ware { slot, .. }, Verb::Use) => DockOrder::Buy { ware: *slot },
            (Thing::Hand(hand), Verb::Shed) => DockOrder::LetGo { crew: hand.id },
            (
                Thing::Hunt(_)
                | Thing::FreeGunSlot
                | Thing::FreePartSlot
                | Thing::Stored(_)
                | Thing::FreeBerth,
                _,
            )
            | (Thing::Hand(_), Verb::Use)
            | (
                Thing::Launch { .. }
                | Thing::Repair
                | Thing::Refuel
                | Thing::Heal
                | Thing::Reactor
                | Thing::System(_)
                | Thing::Design(_)
                | Thing::Gun { .. }
                | Thing::Part { .. }
                | Thing::Loose { .. }
                | Thing::Ware { .. },
                Verb::Shed,
            ) => return None,
        };
        Some(Wish::Dock(order))
    }

    /// What Enter does to it, for the hints.
    pub(super) fn verb(&self) -> Option<&'static str> {
        match self {
            Thing::Launch { .. } => Some("launch"),
            Thing::Repair => Some("repair"),
            Thing::Refuel => Some("refuel"),
            Thing::Heal => Some("heal"),
            Thing::Reactor | Thing::System(_) => Some("build"),
            Thing::Design(_) => Some("fly this one"),
            Thing::Gun { .. } | Thing::Part { .. } => Some("take out"),
            Thing::Spare { .. } | Thing::Loose { .. } => Some("fit"),
            Thing::Hunt(_) => Some("show on the chart"),
            Thing::Ware { ware, .. } => Some(match ware.good {
                Good::Item(_) | Good::Spikes(_) | Good::Design(_) => "buy",
                Good::Crew(_) => "hire",
            }),
            Thing::FreeGunSlot
            | Thing::FreePartSlot
            | Thing::Stored(_)
            | Thing::Hand(_)
            | Thing::FreeBerth => None,
        }
    }

    /// And the key that is rid of it.
    pub(super) fn shed(&self) -> Option<&'static str> {
        match self {
            Thing::Spare { .. } => Some("sell"),
            Thing::Hand(_) => Some("let go"),
            Thing::Launch { .. }
            | Thing::Repair
            | Thing::Refuel
            | Thing::Heal
            | Thing::Hunt(_)
            | Thing::Reactor
            | Thing::System(_)
            | Thing::Design(_)
            | Thing::Gun { .. }
            | Thing::FreeGunSlot
            | Thing::Part { .. }
            | Thing::FreePartSlot
            | Thing::Stored(_)
            | Thing::Loose { .. }
            | Thing::Ware { .. }
            | Thing::FreeBerth => None,
        }
    }

    /// What is said once it is done.
    pub(super) fn done(&self, scene: &Scene<'_>, verb: Verb) -> String {
        let loose = loose_in(scene);
        match (self, verb) {
            (Thing::Launch { .. }, _) => "Away.".to_string(),
            (Thing::Repair, _) => "The hull is whole.".to_string(),
            (Thing::Refuel, _) => "The tank is full.".to_string(),
            (Thing::Heal, _) => "Everybody is well.".to_string(),
            (Thing::Reactor, _) => "The reactor gives one more.".to_string(),
            (Thing::System(system), _) => {
                format!(
                    "Built. One more level in the {}.",
                    words::system_name(*system)
                )
            }
            (Thing::Design(design), _) => format!("You fly the {} now.", design.spec().name),
            (Thing::Gun { gun, .. }, _) => {
                format!("The {} is in the {loose}.", gun.spec().name)
            }
            (Thing::Part { part, .. }, _) => {
                format!("The {} is in the {loose}.", part.spec().name)
            }
            (Thing::Spare { item, .. }, Verb::Use) | (Thing::Loose { item, .. }, _) => {
                format!("The {} is fitted.", words::item_name(*item))
            }
            (Thing::Spare { item, .. }, Verb::Shed) => {
                format!("The {} is sold.", words::item_name(*item))
            }
            (Thing::Ware { ware, .. }, _) => match &ware.good {
                Good::Item(item) => format!(
                    "The {} is in the locker. Fit it on the next page.",
                    words::item_name(*item)
                ),
                Good::Spikes(_) => "The spikes are aboard.".to_string(),
                Good::Crew(recruit) => format!("{} is aboard.", recruit.name.0),
                Good::Design(design) => {
                    format!(
                        "The {} is yours. Fly it from the ship page.",
                        design.spec().name
                    )
                }
            },
            (Thing::Hand(hand), _) => format!("{} has gone.", hand.name.0),
            (
                Thing::Hunt(_)
                | Thing::FreeGunSlot
                | Thing::FreePartSlot
                | Thing::Stored(_)
                | Thing::FreeBerth,
                _,
            ) => String::new(),
        }
    }
}

/// The rows of a list, as things stand.
pub(super) fn things(scene: &Scene<'_>, bench: Bench) -> Vec<Thing> {
    let ship = scene.ship();
    let spec = ship.design.spec();
    match bench {
        Bench::Ship => {
            let mut rows = Vec::new();
            if let Place::Dock { at } = scene.place() {
                rows.push(Thing::Launch { from: at });
            }
            rows.extend([Thing::Repair, Thing::Refuel, Thing::Heal]);
            rows.extend(scene.hunts().into_iter().map(Thing::Hunt));
            rows.push(Thing::Reactor);
            rows.extend(SYSTEMS.map(Thing::System));
            rows.extend(
                scene
                    .captain
                    .designs
                    .iter()
                    .filter(|design| **design != ship.design)
                    .map(|design| Thing::Design(*design)),
            );
            rows
        }
        Bench::Fitting => {
            let mut rows: Vec<Thing> = (0..)
                .zip(&ship.guns)
                .map(|(slot, gun)| Thing::Gun { slot, gun: *gun })
                .collect();
            rows.extend((ship.guns.len()..spec.gun_slots.into()).map(|_| Thing::FreeGunSlot));
            rows.extend(
                (0..)
                    .zip(&ship.parts)
                    .map(|(slot, part)| Thing::Part { slot, part: *part }),
            );
            rows.extend((ship.parts.len()..spec.part_slots.into()).map(|_| Thing::FreePartSlot));
            if let Some(cargo) = scene.cargo() {
                rows.extend(
                    (0..)
                        .zip(&cargo.items)
                        .map(|(place, item)| Thing::Loose { place, item: *item }),
                );
            }
            let is_docked = matches!(scene.place(), Place::Dock { .. });
            rows.extend((0..).zip(&scene.captain.locker).map(|(locker, item)| {
                let item = *item;
                match is_docked {
                    true => Thing::Spare { locker, item },
                    false => Thing::Stored(item),
                }
            }));
            rows
        }
        Bench::Store => match scene.place() {
            Place::Dock { at } => store::stock(scene.map(), at, scene.today())
                .map(|stock| stock.wares)
                .unwrap_or_default()
                .into_iter()
                .zip(0..)
                .map(|(ware, slot)| Thing::Ware {
                    slot: WareSlot(slot),
                    ware,
                })
                .collect(),
            Place::Event { .. }
            | Place::Fight { .. }
            | Place::Out(_)
            | Place::Expedition(_)
            | Place::Homeward(_)
            | Place::Adrift(_) => Vec::new(),
        },
        Bench::Crew => {
            let mut rows: Vec<Thing> = ship.crew.iter().cloned().map(Thing::Hand).collect();
            rows.extend((ship.crew.len()..spec.crew_limit.into()).map(|_| Thing::FreeBerth));
            rows
        }
    }
}

const SYSTEMS: [System; 5] = [
    System::Guns,
    System::Shields,
    System::Engines,
    System::Scanner,
    System::Medbay,
];

pub(super) fn level(systems: &SystemLevels, system: System) -> Level {
    match system {
        System::Guns => systems.guns,
        System::Shields => systems.shields,
        System::Engines => systems.engines,
        System::Scanner => systems.scanner,
        System::Medbay => systems.medbay,
    }
}

/// A row by name, with the one number that says most about it.
pub(super) fn label(scene: &Scene<'_>, thing: &Thing) -> String {
    let ship = scene.ship();
    match thing {
        Thing::Launch { from } => format!("Launch from {}", words::base_name(*from)),
        Thing::Repair => "Repair the hull".to_string(),
        Thing::Refuel => "Fill the tank".to_string(),
        Thing::Heal => "Heal the crew".to_string(),
        Thing::Reactor => format!("reactor {}", ship.reactor.get()),
        Thing::System(system) => format!(
            "{} {}",
            words::system_name(*system),
            level(&ship.systems, *system).0
        ),
        Thing::Design(design) => design.spec().name.to_string(),
        Thing::Gun { gun, .. } => format!("{}, {} power", gun.spec().name, gun.spec().power.0),
        Thing::FreeGunSlot | Thing::FreePartSlot => "free".to_string(),
        Thing::Part { part, .. } => part.spec().name.to_string(),
        Thing::Hunt(hunt) => format!(
            "{} at {}",
            words::opening(hunt.foe.spec().name),
            sector_name(hunt.at)
        ),
        Thing::Spare { item, .. } | Thing::Stored(item) | Thing::Loose { item, .. } => {
            words::item_name(*item).to_string()
        }
        Thing::Ware { ware, .. } => words::good_name(&ware.good),
        Thing::Hand(hand) => hand.name.0.clone(),
        Thing::FreeBerth => "a free berth".to_string(),
    }
}

/// What stands at the right of a row: its price, or why there is none.
pub(super) fn tag(scene: &Scene<'_>, thing: &Thing) -> Said {
    let faint = |words: &str| said(Tone::Faint, words);
    let order = match thing.wish(Verb::Use) {
        Some(Wish::Dock(order)) => order,
        Some(Wish::Helm(order)) => {
            return match scene.try_helm(order) {
                Ok(()) => said(Tone::Good, "ready"),
                Err(_) => said(Tone::Bad, "not ready"),
            };
        }
        None => {
            return match thing {
                Thing::Hand(hand) => said(
                    match hand.health < Health::FULL {
                        true => Tone::Bad,
                        false => Tone::Faint,
                    },
                    words::known_for(&hand.skills),
                ),
                Thing::Hunt(hunt) => match hunt.done {
                    true => faint("won"),
                    false => said(Tone::Good, format!("pays {}", hunt.pays.0)),
                },
                Thing::Stored(_) => faint("at a base"),
                Thing::Launch { .. }
                | Thing::Repair
                | Thing::Refuel
                | Thing::Heal
                | Thing::Reactor
                | Thing::System(_)
                | Thing::Design(_)
                | Thing::Gun { .. }
                | Thing::FreeGunSlot
                | Thing::Part { .. }
                | Thing::FreePartSlot
                | Thing::Spare { .. }
                | Thing::Loose { .. }
                | Thing::Ware { .. }
                | Thing::FreeBerth => faint(""),
            };
        }
    };
    match (scene.price(order), scene.try_dock(order)) {
        (Some(Salvage(0)), Ok(_)) => said(
            Tone::Good,
            match order {
                DockOrder::Repair | DockOrder::Refuel => "free today",
                DockOrder::Heal
                | DockOrder::MoveTo { .. }
                | DockOrder::Fit { .. }
                | DockOrder::TakeOutGun { .. }
                | DockOrder::TakeOutPart { .. }
                | DockOrder::SellSpare { .. }
                | DockOrder::Buy { .. }
                | DockOrder::UpgradeSystem(_)
                | DockOrder::UpgradeReactor
                | DockOrder::SwitchDesign(_)
                | DockOrder::LetGo { .. } => "free",
            },
        ),
        (Some(price), Ok(_)) => said(Tone::Plain, costs(price)),
        (Some(price), Err(_)) => said(Tone::Bad, costs(price)),
        (None, Ok(_)) => faint(""),
        (None, Err(refusal)) => match refusal {
            DockRefusal::NotDocked => faint(match (on_a_trip(order), scene.place()) {
                (OnATrip::Fits | OnATrip::TakesOut, Place::Event { .. }) => "not now",
                (OnATrip::Fits | OnATrip::TakesOut | OnATrip::Never, _) => "at a base",
            }),
            DockRefusal::NotABase => faint("fallen"),
            DockRefusal::NothingToDo => faint(nothing_to_do(scene, order)),
            DockRefusal::BoughtAlready => faint("bought"),
            DockRefusal::Design => faint("yours"),
            DockRefusal::FullSize => faint("as good as it gets"),
            DockRefusal::CrewFull => faint("no berth"),
            DockRefusal::NoFreeSlot => faint(match on_a_trip(order) {
                OnATrip::TakesOut => "hold full",
                OnATrip::Fits | OnATrip::Never => "no slot free",
            }),
            DockRefusal::FittedAlready => faint("one is fitted"),
            DockRefusal::NotEnoughSalvage { cost, .. } => said(Tone::Bad, costs(cost)),
            DockRefusal::NoLitWay
            | DockRefusal::NoSuchThing
            | DockRefusal::NoStore
            | DockRefusal::LastCrew => faint("no"),
        },
    }
}

/// Where what is not fitted goes.
fn loose_in(scene: &Scene<'_>) -> &'static str {
    match scene.place() {
        Place::Out(_) => "hold",
        Place::Dock { .. }
        | Place::Event { .. }
        | Place::Fight { .. }
        | Place::Expedition(_)
        | Place::Homeward(_)
        | Place::Adrift(_) => "locker",
    }
}

/// What of an order can be done with the ship out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OnATrip {
    /// Something goes from the hold into a slot.
    Fits,
    /// And from a slot into the hold.
    TakesOut,
    Never,
}

fn on_a_trip(order: DockOrder) -> OnATrip {
    match order {
        DockOrder::Fit { .. } => OnATrip::Fits,
        DockOrder::TakeOutGun { .. } | DockOrder::TakeOutPart { .. } => OnATrip::TakesOut,
        DockOrder::MoveTo { .. }
        | DockOrder::Repair
        | DockOrder::Refuel
        | DockOrder::Heal
        | DockOrder::SellSpare { .. }
        | DockOrder::Buy { .. }
        | DockOrder::UpgradeSystem(_)
        | DockOrder::UpgradeReactor
        | DockOrder::SwitchDesign(_)
        | DockOrder::LetGo { .. } => OnATrip::Never,
    }
}

/// Why the dock says no, for where the ship is: on a trip the same refusal
/// comes of other things than at a base.
pub(super) fn refused(scene: &Scene<'_>, order: DockOrder, refusal: DockRefusal) -> String {
    match (refusal, on_a_trip(order), scene.place()) {
        (DockRefusal::NotDocked, OnATrip::Fits | OnATrip::TakesOut, Place::Event { .. }) => {
            "First deal with what is here.".to_string()
        }
        (DockRefusal::NoFreeSlot, OnATrip::TakesOut, _) => {
            "The hold is full: there is nowhere to put it before you dock.".to_string()
        }
        (refusal, _, _) => words::dock_refused(refusal),
    }
}

fn costs(price: Salvage) -> String {
    format!("{} salvage", price.0)
}

/// What there is no need for, and whether the day's free one is still there.
fn nothing_to_do(scene: &Scene<'_>, order: DockOrder) -> &'static str {
    let (repair, tank) = free_left(scene);
    match (order, repair, tank) {
        (DockOrder::Repair, true, _) => "whole, a free one left",
        (DockOrder::Repair, false, _) => "whole",
        (DockOrder::Refuel, _, true) => "full, a free one left",
        (DockOrder::Refuel, _, false) => "full",
        (DockOrder::Heal, _, _) => "all well",
        (DockOrder::Buy { .. }, _, _) => "no room for more",
        (
            DockOrder::MoveTo { .. }
            | DockOrder::Fit { .. }
            | DockOrder::TakeOutGun { .. }
            | DockOrder::TakeOutPart { .. }
            | DockOrder::SellSpare { .. }
            | DockOrder::UpgradeSystem(_)
            | DockOrder::UpgradeReactor
            | DockOrder::SwitchDesign(_)
            | DockOrder::LetGo { .. },
            _,
            _,
        ) => "no need",
    }
}

/// Whether the free repair and the free tank of the day are still to have.
pub(super) fn free_left(scene: &Scene<'_>) -> (bool, bool) {
    let had = &scene.captain.today;
    let is_today = had.day == scene.today();
    (
        !(is_today && had.free_repair_used),
        !(is_today && had.free_tank_used),
    )
}

// What a ship is worth

/// A ship as it goes into a fight, and what it is good for on the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Readout {
    pub power: u8,
    /// Power everything aboard could use at once.
    pub wants: u8,
    pub layers: u8,
    pub dodge: Percent,
    pub sees: Sees,
    pub guns: usize,
    /// Guns with power when a fight starts.
    pub guns_fed: usize,
    pub tank: Fuel,
    pub hold: Hold,
}

/// How much of an enemy the scanner shows when a fight starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sees {
    Shape,
    Parts,
    Guns,
    All,
}

impl Sees {
    pub(super) fn words(self) -> &'static str {
        match self {
            Sees::Shape => "only a shape",
            Sees::Parts => "its parts",
            Sees::Guns => "its guns",
            Sees::All => "everything",
        }
    }
}

/// The first beat of a fight in this ship. Whom it is against says nothing
/// about the ship.
pub(super) fn at_stations(ship: &Ship) -> Fight {
    engine::start(&FightSetup {
        ship: ship.clone(),
        foe: FoeId::Lurk,
        condition: None,
        luck: RollSeed(0),
    })
}

pub(super) fn readout(ship: &Ship) -> Readout {
    let fight = at_stations(ship);
    let view = sight::view(&fight);
    let systems = &ship.systems;
    let guns: u8 = ship.guns.iter().map(|gun| gun.spec().power.0).sum();
    Readout {
        power: ship.reactor.get(),
        wants: guns.min(systems.guns.0)
            + systems.shields.0
            + systems.engines.0
            + systems.scanner.0
            + systems.medbay.0,
        layers: fight.captain.shields.up.0,
        dodge: view.gauges.dodge,
        sees: match view.foe {
            FoeSight::Shape(_) => Sees::Shape,
            FoeSight::Parts { .. } => Sees::Parts,
            FoeSight::Guns { .. } => Sees::Guns,
            FoeSight::Whole { .. } => Sees::All,
        },
        guns: ship.guns.len(),
        guns_fed: view
            .gauges
            .charges
            .iter()
            .filter(|charge| match charge {
                GunCharge::Dark => false,
                GunCharge::Charging(_) | GunCharge::Ready => true,
            })
            .count(),
        tank: stowage::tank_size(ship),
        hold: ship.design.spec().hold,
    }
}

/// What is different, in words.
fn changes(before: &Readout, after: &Readout) -> Vec<Row> {
    let mut told = Vec::new();
    let mut number = |what: &str, before: u32, after: u32, unit: &str| {
        if before != after {
            let tone = match after > before {
                true => Tone::Good,
                false => Tone::Bad,
            };
            told.push(say(tone, format!("{what} {before}{unit} → {after}{unit}")));
        }
    };
    number("power", before.power.into(), after.power.into(), "");
    number("layers", before.layers.into(), after.layers.into(), "");
    number("dodge", before.dodge.0.into(), after.dodge.0.into(), "%");
    number("tank", before.tank.0.into(), after.tank.0.into(), "");
    number("hold", before.hold.salvage.0, after.hold.salvage.0, "");
    number(
        "guns fed",
        before.guns_fed as u32,
        after.guns_fed as u32,
        "",
    );
    if before.sees != after.sees {
        told.push(say(
            match (before.sees as u8) < after.sees as u8 {
                true => Tone::Good,
                false => Tone::Bad,
            },
            format!("sees {} → {}", before.sees.words(), after.sees.words()),
        ));
    }
    told
}

/// The ship once the row is done, whatever it costs. A ware that fits a
/// slot is shown fitted, because in the locker it is worth nothing yet.
/// `None` when it changes nothing about the ship, or cannot be done.
fn after(scene: &Scene<'_>, thing: &Thing) -> Option<Ship> {
    const MONEY_IS_NO_MATTER: Salvage = Salvage(1_000_000);
    let Some(Wish::Dock(order)) = thing.wish(Verb::Use) else {
        return None;
    };
    let mut rich = scene.captain.clone();
    rich.bank = MONEY_IS_NO_MATTER;
    let act =
        |captain: &mut Captain, order| dock::act(captain, scene.map(), order, scene.today()).ok();
    act(&mut rich, order)?;
    if let Thing::Ware {
        ware: Ware {
            good: Good::Item(_),
            ..
        },
        ..
    } = thing
    {
        let last = u8::try_from(rich.locker.len().checked_sub(1)?).ok()?;
        act(&mut rich, DockOrder::Fit { locker: last })?;
    }
    Some(rich.ship)
}

/// The hull a row is about, when it is not the one they fly.
pub(super) fn hull_of(thing: &Thing) -> Option<HullId> {
    match thing {
        Thing::Design(design)
        | Thing::Ware {
            ware:
                Ware {
                    good: Good::Design(design),
                    ..
                },
            ..
        } => Some(*design),
        Thing::Launch { .. }
        | Thing::Repair
        | Thing::Refuel
        | Thing::Heal
        | Thing::Reactor
        | Thing::System(_)
        | Thing::Gun { .. }
        | Thing::FreeGunSlot
        | Thing::Part { .. }
        | Thing::FreePartSlot
        | Thing::Spare { .. }
        | Thing::Stored(_)
        | Thing::Loose { .. }
        | Thing::Hunt(_)
        | Thing::Ware { .. }
        | Thing::Hand(_)
        | Thing::FreeBerth => None,
    }
}

/// What a row is, in full: its name, then what matters most first.
pub(super) struct Detail {
    pub title: String,
    pub rows: Vec<Row>,
}

pub(super) fn detail(scene: &Scene<'_>, thing: &Thing) -> Detail {
    let ship = scene.ship();
    let now = readout(ship);
    let plain = |words: String| say(Tone::Plain, words);
    let faint = |words: &str| say(Tone::Faint, words);
    let gains = || match after(scene, thing) {
        Some(after) => changes(&now, &readout(&after)),
        None => Vec::new(),
    };
    let (title, mut lines) = match thing {
        Thing::Launch { from } => (
            format!("Launch from {}", words::base_name(*from)),
            match scene.try_helm(HelmOrder::Launch { from: *from }) {
                Ok(()) => vec![
                    plain(format!(
                        "You at the helm, jump by jump. The tank holds {}.",
                        count(ship.tank.0.into(), "jump", "jumps")
                    )),
                    faint(
                        "A dark sector you clear gives its jump back. The chart has other bases to leave from, and expeditions.",
                    ),
                ],
                Err(refusal) => vec![say(Tone::Bad, words::helm_refused(refusal))],
            },
        ),
        Thing::Repair => (
            "Repair the hull".to_string(),
            vec![
                plain(format!("{} of {}.", ship.hull.0, ship.design.spec().hull.0)),
                match (free_left(scene).0, scene.price(DockOrder::Repair)) {
                    (true, Some(price)) => faint(&words::full_repair(price)),
                    (true, None) => faint("The first repair of the day is free."),
                    (false, _) => {
                        faint("Today's free repair is used. A yard repairs at half the price.")
                    }
                },
            ],
        ),
        Thing::Refuel => (
            "Fill the tank".to_string(),
            vec![
                plain(format!("{} of {} jumps.", ship.tank.0, now.tank.0)),
                faint(match free_left(scene).1 {
                    true => "The first tank of the day is free.",
                    false => "Today's free tank is used.",
                }),
            ],
        ),
        Thing::Heal => (
            "Heal the crew".to_string(),
            vec![
                plain(match hurt(ship) {
                    0 => "Nobody is hurt.".to_string(),
                    n => format!("{} hurt.", count(n, "is", "are")),
                }),
                faint("Always free at a base."),
            ],
        ),
        Thing::Reactor => {
            let mut lines = gains();
            lines.push(plain(format!(
                "It gives {} power. Everything aboard could use {}.",
                now.power, now.wants
            )));
            lines.push(faint(match now.wants > now.power {
                true => "You choose in the fight what goes without.",
                false => "More only helps once there is more to feed.",
            }));
            ("The reactor".to_string(), lines)
        }
        Thing::System(system) => {
            let mut lines = gains();
            if lines.is_empty()
                && scene.try_dock(DockOrder::UpgradeSystem(*system)) != Err(DockRefusal::FullSize)
            {
                lines.push(plain(
                    "The reactor has nothing left for another level: you would have to take it from something else.".to_string(),
                ));
            }
            lines.push(plain(words::system_does(*system).to_string()));
            if *system == System::Scanner {
                lines.extend(scanner_lines(now.sees));
            }
            (
                format!(
                    "{}, level {} of {}",
                    words::opening(words::system_name(*system)),
                    level(&ship.systems, *system).0,
                    dock::level_cap(*system).0
                ),
                lines,
            )
        }
        Thing::Design(design) => (
            format!("The {}", design.spec().name),
            hull_lines(design.spec(), ship.design.spec()),
        ),
        Thing::Gun { gun, .. } => (gun.spec().name.to_string(), gun_lines(*gun, ship, None)),
        Thing::Part { part, .. } => (
            part.spec().name.to_string(),
            words::part_does(*part).into_iter().map(plain).collect(),
        ),
        Thing::Spare { item, .. } | Thing::Loose { item, .. } | Thing::Stored(item) => {
            item_lines(*item, ship, gains())
        }
        Thing::Hunt(hunt) => (
            format!("A hunt at {}", sector_name(hunt.at)),
            hunt_lines(scene, *hunt),
        ),
        Thing::Ware { ware, .. } => match &ware.good {
            Good::Item(item) => item_lines(*item, ship, gains()),
            Good::Spikes(_) => (
                "Spikes".to_string(),
                vec![
                    plain(format!(
                        "You carry {} of {}.",
                        ship.spikes.0,
                        ship.design.spec().spikes.0
                    )),
                    faint("A spike gun fires one a shot. They take no room in the hold."),
                ],
            ),
            Good::Crew(recruit) => {
                let mut lines = vec![plain(format!(
                    "{}.",
                    words::opening(&words::known_for(&recruit.skills))
                ))];
                lines.extend(skill_lines(&recruit.skills));
                lines.push(faint(
                    match (thing.wish(Verb::Use), stowage::has_berth(ship)) {
                        (Some(Wish::Dock(order)), _) if scene.price(order) == Some(Salvage(0)) => {
                            "With fewer than two aboard, somebody at home signs on for nothing."
                        }
                        (_, true) => "There is a berth free.",
                        (_, false) => "Every berth is taken.",
                    },
                ));
                (recruit.name.0.clone(), lines)
            }
            Good::Design(design) => (
                format!("The {}", design.spec().name),
                hull_lines(design.spec(), ship.design.spec()),
            ),
        },
        Thing::Hand(hand) => {
            let mut lines = vec![plain(format!(
                "{}, {}.",
                words::opening(&words::known_for(&hand.skills)),
                words::health_word(hand.health)
            ))];
            lines.extend(skill_lines(&hand.skills));
            (hand.name.0.clone(), lines)
        }
        Thing::FreeGunSlot => (
            "A free gun slot".to_string(),
            vec![plain(format!(
                "Pick a gun in the {} to fit it here.",
                loose_in(scene)
            ))],
        ),
        Thing::FreePartSlot => (
            "A free part slot".to_string(),
            vec![plain(format!(
                "Pick a part in the {} to fit it here.",
                loose_in(scene)
            ))],
        ),
        Thing::FreeBerth => (
            "A free berth".to_string(),
            vec![plain(
                match scene.hires_for_nothing() {
                    true => "At home somebody signs on for nothing until there are two aboard.",
                    false => "Stores have somebody looking for work, and so do some events.",
                }
                .to_string(),
            )],
        ),
    };
    if let Thing::Spare { item, .. } = thing {
        lines.push(faint(&format!(
            "Sells for {} salvage.",
            dock::sells_for(*item).0
        )));
    }
    if is_changed_on_a_trip(scene, thing) {
        lines.push(faint(
            "Fitting is free out here too, but not in a fight or an event. The locker, the store, selling and repairs are at a base.",
        ));
    }
    Detail { title, rows: lines }
}

/// Whether a row is one of those a trip can change.
fn is_changed_on_a_trip(scene: &Scene<'_>, thing: &Thing) -> bool {
    match (scene.place(), thing.group()) {
        (Place::Out(_), Group::Guns | Group::Parts | Group::Hold | Group::Locker) => true,
        (
            Place::Out(_),
            Group::Ready
            | Group::Hunts
            | Group::Build
            | Group::Designs
            | Group::Shelf
            | Group::Crew,
        )
        | (
            Place::Dock { .. }
            | Place::Event { .. }
            | Place::Fight { .. }
            | Place::Expedition(_)
            | Place::Homeward(_)
            | Place::Adrift(_),
            _,
        ) => false,
    }
}

/// A hunt as a captain weighs it: what it is worth, how far it is, and what
/// waits there.
fn hunt_lines(scene: &Scene<'_>, hunt: Hunt) -> Vec<Row> {
    let far = |from| {
        format!(
            "{} from the ship. The fight starts as you jump in.",
            count(jumps(from, hunt.at).into(), "jump", "jumps")
        )
    };
    let mut rows = vec![match hunt.done {
        true => say(Tone::Good, "Won. There are others tomorrow."),
        false => say(
            Tone::Good,
            format!(
                "Pays {} salvage, and now and then something to fit.",
                hunt.pays.0
            ),
        ),
    }];
    rows.push(say(
        Tone::Plain,
        match scene.place() {
            Place::Dock { at } => far(at),
            Place::Event { voyage, .. } | Place::Fight { voyage } | Place::Out(voyage) => {
                far(voyage.at)
            }
            Place::Expedition(_) | Place::Homeward(_) | Place::Adrift(_) => {
                "Nobody flies there before the ship is back.".to_string()
            }
        },
    ));
    rows.extend(chart::foe_rows(hunt.foe));
    rows.extend(hunt.condition.map(chart::bend));
    rows.push(say(
        Tone::Faint,
        "The sector is lit already: a win lights nothing.",
    ));
    rows
}

/// What each point of power in the scanner shows of an enemy, and how much
/// of that there is before anybody has touched the board.
fn scanner_lines(at_first: Sees) -> [Row; 2] {
    let steps = [Sees::Parts, Sees::Guns, Sees::All]
        .into_iter()
        .zip(1..)
        .map(|(sees, power)| format!("{power} {}", sees.words()))
        .collect::<Vec<_>>()
        .join(", ");
    [
        say(
            Tone::Plain,
            format!(
                "Power in it shows more of an enemy: {steps}. With none you see {}.",
                Sees::Shape.words()
            ),
        ),
        say(
            Tone::Faint,
            match at_first {
                Sees::Shape => {
                    "It gets no power as a fight starts. Give it some when you want to look."
                }
                Sees::Parts | Sees::Guns | Sees::All => {
                    "It has power as a fight starts. Take it away when something else needs it more."
                }
            },
        ),
    ]
}

fn hurt(ship: &Ship) -> u32 {
    let hurt = ship.crew.iter().filter(|hand| hand.health < Health::FULL);
    u32::try_from(hurt.count()).unwrap_or(u32::MAX)
}

/// What somebody is good at is worth a line each.
fn skill_lines(skills: &Skills) -> Vec<Row> {
    words::SKILLS
        .into_iter()
        .filter(|skill| skills.practice(*skill).mastery() > Mastery::Green)
        .map(|skill| {
            say(
                Tone::Plain,
                format!(
                    "{}: {}.",
                    words::opening(words::skill_name(skill)),
                    words::skill_does(skill)
                ),
            )
        })
        .collect()
}

/// What something would do for this ship, under its name.
pub(super) fn item_lines(item: Item, ship: &Ship, gains: Vec<Row>) -> (String, Vec<Row>) {
    match item {
        Item::Gun(gun) => (
            gun.spec().name.to_string(),
            gun_lines(gun, ship, Some(gains)),
        ),
        Item::Part(part) => {
            let mut lines = gains;
            lines.extend(
                words::part_does(part)
                    .into_iter()
                    .map(|words| say(Tone::Plain, words)),
            );
            (part.spec().name.to_string(), lines)
        }
    }
}

/// A gun, and what it would mean for this ship to carry it. `gains` for one
/// that is not fitted.
fn gun_lines(gun: GunId, ship: &Ship, gains: Option<Vec<Row>>) -> Vec<Row> {
    let spec = gun.spec();
    let mut lines = vec![say(
        Tone::Plain,
        format!(
            "{} power, ready in {}. {}",
            spec.power.0,
            words::seconds(spec.charge),
            words::gun_answers(spec.action)
        ),
    )];
    lines.extend(
        words::gun_does(spec)
            .into_iter()
            .map(|words| say(Tone::Plain, words)),
    );
    let Some(gains) = gains else {
        return lines;
    };
    lines.splice(1..1, gains);
    let others: u8 = ship.guns.iter().map(|gun| gun.spec().power.0).sum();
    let wants = others + spec.power.0;
    if ship.guns.len() >= usize::from(ship.design.spec().gun_slots) {
        lines.push(say(
            Tone::Bad,
            "Every gun slot is taken: one has to come out. Fitted now:",
        ));
        lines.extend(ship.guns.iter().map(|fitted| {
            let fitted = fitted.spec();
            say(
                Tone::Faint,
                format!(
                    "{}: {} power, {}, {}",
                    fitted.name,
                    fitted.power.0,
                    words::seconds(fitted.charge),
                    words::gun_in_brief(fitted.action)
                ),
            )
        }));
    } else if wants > ship.systems.guns.0 {
        lines.insert(
            1,
            say(
                Tone::Bad,
                format!(
                    "All guns together would want {wants} power and the gun room takes {}.",
                    ship.systems.guns.0
                ),
            ),
        );
    }
    lines
}

/// A hull beside the one they fly.
fn hull_lines(hull: &HullSpec, now: &HullSpec) -> Vec<Row> {
    let against = |what: &str, new: u32, old: u32| {
        say(
            match new.cmp(&old) {
                std::cmp::Ordering::Greater => Tone::Good,
                std::cmp::Ordering::Equal => Tone::Plain,
                std::cmp::Ordering::Less => Tone::Bad,
            },
            format!("{what} {new} (yours {old})"),
        )
    };
    vec![
        say(Tone::Plain, format!("{}.", words::opening(hull.blurb))),
        against("hull", hull.hull.0.into(), now.hull.0.into()),
        against("gun slots", hull.gun_slots.into(), now.gun_slots.into()),
        against("part slots", hull.part_slots.into(), now.part_slots.into()),
        against("berths", hull.crew_limit.into(), now.crew_limit.into()),
        against("tank", hull.tank.0.into(), now.tank.0.into()),
        against("hold", hull.hold.salvage.0, now.hold.salvage.0),
    ]
}
