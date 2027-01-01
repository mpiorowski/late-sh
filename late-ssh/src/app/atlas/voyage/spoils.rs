//! What a sector gives up: what a beaten foe leaves, what lighting it turns
//! up, and the wrecks in it. The same for a trip flown by hand and for an
//! expedition. Pure.

use super::encounter::{self, Belt};
use super::model::Cargo;
use crate::app::atlas::base::{store, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::Hold;
use crate::app::atlas::expedition::{Light, Salvage, Survey};
use crate::app::atlas::house::model::{Deed, HouseMap, OwnedWreck, WorldPhase};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::site::Rarity;
use crate::app::atlas::unit::{CaptainId, Percent};
use crate::app::atlas::world::{Coord, Dice, HiddenSlot, Richness, SiteSlot};

/// The chance a search turns something up where there is something left, and
/// what each level of the scanner adds.
const SEARCH_ODDS: u8 = 20;
const SEARCH_ODDS_A_LEVEL: u8 = 15;
const SEARCH_ODDS_MAX: u8 = 90;

/// What came of something out there: what was brought aboard, and what the
/// house is told.
pub(super) struct Came {
    pub gained: Cargo,
    pub deeds: Vec<Deed>,
}

impl Came {
    pub(super) fn nothing() -> Came {
        Came {
            gained: Cargo::EMPTY,
            deeds: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, other: Came) {
        self.gained.add(other.gained);
        self.deeds.extend(other.deeds);
    }
}

/// What beating `foe` at `at` leaves: its loot by how rich the sector is,
/// and by luck something of the sector's tier. Rounded up, so it is always
/// more than the [`bounty`] on the same foe.
pub(super) fn loot(
    map: &HouseMap,
    at: Coord,
    foe: FoeId,
    ship: &Ship,
    cargo: &mut Cargo,
    dice: &mut Dice,
) -> Cargo {
    let loot = foe.spec().loot;
    let share = match map.world.sector(at).richness {
        Richness::Barren => 110,
        Richness::Thin => 115,
        Richness::Fair => 120,
        Richness::Rich => 135,
    };
    let items = match dice.chance(loot.item) {
        true => vec![any_item(map, at, dice)],
        false => Vec::new(),
    };
    let salvage = arm(ship, (loot.salvage.0 * share).div_ceil(100));
    cargo.stow(Cargo { salvage, items }, hold(ship))
}

/// What beating `foe` on a hunt or a dim sector pays: less than the same one
/// leaves in the dark, where there is a sector to light as well.
pub(super) fn bounty(foe: FoeId, ship: &Ship) -> Salvage {
    arm(ship, foe.spec().loot.salvage.0)
}

/// What is brought away from a hunt or a dim sector at `at`: the bounty, and
/// half as often as from a nest something of the sector's tier.
pub(super) fn trophy(
    map: &HouseMap,
    at: Coord,
    foe: FoeId,
    ship: &Ship,
    cargo: &mut Cargo,
    dice: &mut Dice,
) -> Cargo {
    let items = match dice.chance(Percent(foe.spec().loot.item.0 / 2)) {
        true => vec![any_item(map, at, dice)],
        false => Vec::new(),
    };
    let salvage = bounty(foe, ship);
    cargo.stow(Cargo { salvage, items }, hold(ship))
}

/// A gun or a part of the sector's tier.
pub(super) fn any_item(map: &HouseMap, at: Coord, dice: &mut Dice) -> Item {
    *dice.pick(&store::found_in(encounter::tier(&map.world, at)))
}

/// What lies at `at` is dealt with: light it if it is dark, find its main
/// site, and take in every wreck. One the dark had taken has nothing left to
/// find. Somebody else may have lit it since the ship came, and in a finished
/// world nothing is lit any more.
pub(super) fn clear(
    map: &HouseMap,
    me: CaptainId,
    at: Coord,
    ship: &Ship,
    cargo: &mut Cargo,
) -> Came {
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return Came::nothing(),
    }
    let mut came = Came::nothing();
    match map.chart.survey(at) {
        Survey::Dark | Survey::Scouted => {
            came.deeds.push(Deed::Lit { at });
            if map.world.sector(at).site(SiteSlot::Main).is_some() {
                came.add(find(map, at, SiteSlot::Main, ship, cargo));
            }
        }
        Survey::Taken { .. } => came.deeds.push(Deed::TakenBack { at }),
        Survey::Lit { .. } => {}
    }
    came.add(recover(map, me, at, ship, cargo));
    came
}

/// The shade on a sector that was dim when the fight for it began is beaten:
/// it is held, or taken back if the night fell since, unless somebody else
/// was first.
pub(super) fn keep(
    map: &HouseMap,
    me: CaptainId,
    at: Coord,
    ship: &Ship,
    cargo: &mut Cargo,
) -> Came {
    let mut came = Came::nothing();
    match map.chart.survey(at) {
        Survey::Lit {
            light: Light::Dim, ..
        } => came.deeds.push(Deed::Held { at }),
        Survey::Taken { .. } => came.deeds.push(Deed::TakenBack { at }),
        Survey::Lit {
            light: Light::Steady,
            ..
        }
        | Survey::Dark
        | Survey::Scouted => {}
    }
    came.add(recover(map, me, at, ship, cargo));
    came
}

/// Become the finder of the site in `slot`, which is there.
fn find(map: &HouseMap, at: Coord, slot: SiteSlot, ship: &Ship, cargo: &mut Cargo) -> Came {
    let pays = match map
        .world
        .sector(at)
        .site(slot)
        .map(|site| site.kind.rarity())
    {
        None => 0,
        Some(Rarity::Common) => 3,
        Some(Rarity::Uncommon) => 6,
        Some(Rarity::Rare) => 15,
        Some(Rarity::Singular) => 40,
    };
    let gained = Cargo {
        salvage: arm(ship, pays),
        items: Vec::new(),
    };
    Came {
        gained: cargo.stow(gained, hold(ship)),
        deeds: vec![Deed::Found { at, slot }],
    }
}

/// Look a lit sector over for its next hidden site. The chance is the
/// scanner's, and coming up empty says nothing of whether there is one.
pub(super) fn search(
    map: &HouseMap,
    at: Coord,
    ship: &Ship,
    cargo: &mut Cargo,
    dice: &mut Dice,
) -> (Option<SiteSlot>, Came) {
    let odds = SEARCH_ODDS
        .saturating_add(SEARCH_ODDS_A_LEVEL.saturating_mul(stowage::scanner(ship).0))
        .min(SEARCH_ODDS_MAX);
    let seen = dice.chance(Percent(odds));
    let slot =
        next_hidden(map, at).filter(|slot| seen && map.world.sector(at).site(*slot).is_some());
    match slot {
        Some(slot) => (Some(slot), find(map, at, slot, ship, cargo)),
        None => (None, Came::nothing()),
    }
}

/// What a ship with nothing else to do picks up in a sector that is lit
/// already: a little, more where it is rich and farther out, and there every
/// day. Kept under what any hunt in the same belt pays, because it is certain
/// and somebody will do nothing else.
pub(super) fn glean(map: &HouseMap, at: Coord, ship: &Ship, cargo: &mut Cargo) -> Cargo {
    let rich = match map.world.sector(at).richness {
        Richness::Barren => 3,
        Richness::Thin => 4,
        Richness::Fair | Richness::Rich => 5,
    };
    let far = match encounter::belt(at) {
        Belt::Near => 1,
        Belt::Mid => 2,
        Belt::Far => 3,
        Belt::Deep => 5,
    };
    let gained = Cargo {
        salvage: arm(ship, rich * far),
        items: Vec::new(),
    };
    cargo.stow(gained, hold(ship))
}

/// The hidden site a search of `at` is after, there or not; `None` when both
/// are found or the sector is dark.
pub(super) fn next_hidden(map: &HouseMap, at: Coord) -> Option<SiteSlot> {
    match map.chart.survey(at) {
        Survey::Dark | Survey::Scouted | Survey::Taken { .. } => None,
        Survey::Lit {
            one_found: false, ..
        } => Some(SiteSlot::Hidden(HiddenSlot::One)),
        Survey::Lit {
            one_found: true,
            two_found: false,
            ..
        } => Some(SiteSlot::Hidden(HiddenSlot::Two)),
        Survey::Lit {
            one_found: true,
            two_found: true,
            ..
        } => None,
    }
}

/// Take in every wreck at `at`: half its salvage to the finder, and the rest
/// and every gun and part set aside for the owner. All of it to whoever
/// recovers their own or that of an owner who is gone.
pub(super) fn recover(
    map: &HouseMap,
    me: CaptainId,
    at: Coord,
    ship: &Ship,
    cargo: &mut Cargo,
) -> Came {
    let mut came = Came::nothing();
    for OwnedWreck { wreck, owner } in map.wrecks.iter().filter(|lost| lost.wreck.at == at) {
        let (mine, owed) = match owner {
            Some(owner) if *owner != me => halves(&wreck.cargo),
            Some(_) | None => (wreck.cargo.clone(), Cargo::EMPTY),
        };
        let gained = match stowage::map_parts(ship).carries_wrecks {
            true => {
                cargo.add(mine.clone());
                mine
            }
            false => cargo.stow(mine, hold(ship)),
        };
        came.add(Came {
            gained,
            deeds: vec![Deed::WreckRecovered {
                wreck: wreck.id,
                at,
                owner: *owner,
                owed,
            }],
        });
    }
    came
}

/// The finder's fee and what goes back to the owner. The odd salvage is the
/// finder's. No things are: a wreck would be a way to hand them over.
fn halves(cargo: &Cargo) -> (Cargo, Cargo) {
    let theirs = Cargo {
        salvage: Salvage(cargo.salvage.0 / 2),
        items: cargo.items.clone(),
    };
    let mine = Cargo {
        salvage: Salvage(cargo.salvage.0 - theirs.salvage.0),
        items: Vec::new(),
    };
    (mine, theirs)
}

/// Half of a cargo, for a tow: the odd salvage and the odd item stay.
pub(super) fn half(cargo: &Cargo) -> Cargo {
    Cargo {
        salvage: Salvage(cargo.salvage.0.div_ceil(2)),
        items: cargo.items[..cargo.items.len().div_ceil(2)].to_vec(),
    }
}

/// With what the ship's parts add to everything it clears.
fn arm(ship: &Ship, salvage: u32) -> Salvage {
    let more = u32::from(stowage::map_parts(ship).more_salvage.0);
    Salvage((salvage * (100 + more)).div_ceil(100))
}

pub(super) fn hold(ship: &Ship) -> Hold {
    ship.design.spec().hold
}
