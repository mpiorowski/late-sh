//! What each base has on its shelf today, and what a thing is worth. A pure
//! function of the world, the base, how far it is built and the day, so
//! nothing of it is stored and every captain sees the same.
//!
//! What a captain has bought is on the captain (`Today::bought`): each thing on
//! a shelf once a day, but spikes as often as they are asked for.

use chrono::{Datelike, NaiveDate};

use super::model::{Good, OutpostLevel, Stock, Ware};
use super::outpost;
use super::stowage;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{HullFrom, Market, PartFrom, Tier};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::stations;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::model::HouseMap;
use crate::app::atlas::ship::model::{Item, Practice, Skill};
use crate::app::atlas::unit::{Percent, Spikes};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::world::{Coord, Dice, HOME, Stream};

/// What somebody able at one thing asks to sign on, and a veteran.
pub(super) const ABLE_WAGE: Salvage = Salvage(15);
const VETERAN_WAGE: Salvage = Salvage(90);
/// How many recruits in a hundred are veterans, where the store is good
/// enough for them.
const VETERANS: Percent = Percent(25);

/// A bundle of spikes, and its price.
const SPIKES: Spikes = Spikes(3);
const SPIKES_PRICE: Salvage = Salvage(6);

const SKILLS: [Skill; 6] = [
    Skill::Helm,
    Skill::Engines,
    Skill::Shields,
    Skill::Guns,
    Skill::Repair,
    Skill::Fighting,
];

/// How much of each a store has.
struct Shelf {
    /// The best it sells.
    tier: Tier,
    guns: usize,
    parts: usize,
    recruits: usize,
    /// The chance it has a hull design.
    design: Percent,
    veterans: bool,
}

/// `None` where there is no store: a base under a yard, or no base. Home
/// always has one.
pub fn stock(map: &HouseMap, base: Coord, day: NaiveDate) -> Option<Stock> {
    let local = encounter::tier(&map.world, base);
    let shelf = match (base == HOME, outpost::level_at(map, base)) {
        (true, _) => Shelf {
            tier: Tier::Mid,
            guns: 2,
            parts: 1,
            // An empty ship always finds somebody at home.
            recruits: 2,
            design: Percent(25),
            veterans: false,
        },
        (false, None | Some(OutpostLevel::Post)) => return None,
        (false, Some(OutpostLevel::Yard)) => Shelf {
            tier: local,
            guns: 2,
            parts: 2,
            recruits: 1,
            design: Percent(35),
            veterans: false,
        },
        (false, Some(OutpostLevel::Beacon)) => Shelf {
            tier: outward(local),
            guns: 3,
            parts: 3,
            recruits: 2,
            design: Percent(60),
            veterans: true,
        },
    };
    let mut dice = map.world.dice(Stream::Shelf {
        base,
        // A day before the common era has no store.
        day: day.num_days_from_ce().unsigned_abs(),
    });
    let mut wares = Vec::new();
    let mut guns = guns_to(shelf.tier);
    if base == HOME {
        // The plainest gun, every day: a second one to shoot with is what the
        // first weeks hang on, and it is not left to the luck of the shelf.
        let plain = Item::Gun(GunId::LightPulse);
        guns.retain(|(gun, _)| *gun != plain);
        wares.extend(worth(plain).map(|price| Ware {
            good: Good::Item(plain),
            price,
        }));
    }
    wares.extend(items(guns, shelf.guns, &mut dice));
    wares.extend(items(parts_to(shelf.tier), shelf.parts, &mut dice));
    wares.push(Ware {
        good: Good::Spikes(SPIKES),
        price: SPIKES_PRICE,
    });
    for _ in 0..shelf.recruits {
        let veteran = dice.chance(VETERANS) && shelf.veterans;
        let (practice, price) = match veteran {
            true => (Practice::VETERAN, VETERAN_WAGE),
            false => (Practice::ABLE, ABLE_WAGE),
        };
        let skill = *dice.pick(&SKILLS);
        wares.push(Ware {
            good: Good::Crew(stowage::recruit(skill, practice, &mut dice)),
            price,
        });
    }
    let designs: Vec<Ware> = HullId::ALL
        .into_iter()
        .filter_map(|design| match design.spec().from {
            HullFrom::Sold { price, tier } if tier <= shelf.tier => Some(Ware {
                good: Good::Design(design),
                price,
            }),
            HullFrom::Sold { .. } | HullFrom::Start | HullFrom::Found => None,
        })
        .collect();
    if !designs.is_empty() && dice.chance(shelf.design) {
        wares.push(dice.pick(&designs).clone());
    }
    Some(Stock { base, day, wares })
}

/// What a gun or a part costs new; `None` for what is part of a body.
pub fn worth(item: Item) -> Option<Salvage> {
    match item {
        Item::Gun(gun) => match gun.spec().market {
            Market::Ships { price, .. } => Some(price),
            Market::Stations => stations::price(item),
            Market::Bodies => None,
        },
        Item::Part(part) => match part.spec().from {
            PartFrom::Stores { price, .. } => Some(price),
            PartFrom::Stations => stations::price(item),
        },
    }
}

/// Every gun and part found in a tier: its own, or where the tables have
/// none, the tier's before it. Never empty.
pub(in crate::app::atlas) fn found_in(tier: Tier) -> Vec<Item> {
    let every: Vec<(Item, Tier)> = guns_to(tier).into_iter().chain(parts_to(tier)).collect();
    encounter::inward(tier)
        .iter()
        .map(|tier| -> Vec<Item> {
            every
                .iter()
                .filter(|(_, from)| from == tier)
                .map(|(item, _)| *item)
                .collect()
        })
        .find(|items| !items.is_empty())
        .expect("something is found around home")
}

fn guns_to(best: Tier) -> Vec<(Item, Tier)> {
    GunId::ALL
        .into_iter()
        .filter_map(|gun| match gun.spec().market {
            Market::Ships { tier, .. } if tier <= best => Some((Item::Gun(gun), tier)),
            Market::Ships { .. } | Market::Stations | Market::Bodies => None,
        })
        .collect()
}

fn parts_to(best: Tier) -> Vec<(Item, Tier)> {
    PartId::ALL
        .into_iter()
        .filter_map(|part| match part.spec().from {
            PartFrom::Stores { tier, .. } if tier <= best => Some((Item::Part(part), tier)),
            PartFrom::Stores { .. } | PartFrom::Stations => None,
        })
        .collect()
}

/// Up to `count` different ones. The first is of the best tier there is on
/// offer, so a store farther out is worth the trip.
fn items(mut from: Vec<(Item, Tier)>, count: usize, dice: &mut Dice) -> Vec<Ware> {
    let mut wares = Vec::new();
    while wares.len() < count && !from.is_empty() {
        let best = from.iter().map(|(_, tier)| *tier).max();
        let open: Vec<usize> = (0..from.len())
            .filter(|place| !wares.is_empty() || Some(from[*place].1) == best)
            .collect();
        let (item, _) = from.swap_remove(*dice.pick(&open));
        if let Some(price) = worth(item) {
            wares.push(Ware {
                good: Good::Item(item),
                price,
            });
        }
    }
    wares
}

/// The next tier out that anything is sold in.
fn outward(tier: Tier) -> Tier {
    match tier {
        Tier::Near => Tier::Mid,
        Tier::Mid => Tier::Far,
        Tier::Far | Tier::Deep | Tier::Source => Tier::Deep,
    }
}
