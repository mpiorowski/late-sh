// Gold services: the late-game reasons to keep a purse.
//
// Players reported that past the market's last tier gold only buys potions.
// Two services fix that, one for power and one for standing, and both scale
// into the millions an Archipelago character earns:
//
// - **Tempering** (`TEMPER_RANKS`): Embergate's master smith tempers a gear
//   *slot*, adding a share of whatever is worn there to its stats. The temper
//   is fitted to the wearer, so it carries over when the piece in that slot is
//   replaced: gold spent here is never thrown away by a better drop. Ranks are
//   gated by level and priced steeply, and the bonus is bounded
//   (`TEMPER_PCT_PER_RANK` x the rank count), so it sharpens a kit without
//   replacing the hunt for one.
// - **Patronage** (`PATRON_TIERS`): an alms-coffer at Embergate's temple
//   takes donations toward a ladder of public titles. Pure standing, no power,
//   so it can run to sums no other sink asks for.
//
// Data and pure maths only; the actions and the panel are in `svc.rs`.

use super::items::{Slot, StatMods};

/// One temper rank: the level the smith asks of you before attempting it, and
/// the fee per slot.
#[derive(Clone, Copy, Debug)]
pub struct TemperRank {
    pub min_level: i32,
    pub price: i64,
}

/// Each temper rank adds this percent of the slot's worn stats.
pub const TEMPER_PCT_PER_RANK: i32 = 2;

/// The rank ladder, cheapest first. Rank `n` (1-based) is `TEMPER_RANKS[n-1]`.
/// Eight slots tempered to the top cost a little over 80 million, which is
/// a long road even at Archipelago income, and the top bonus is +16%.
pub const TEMPER_RANKS: [TemperRank; 8] = [
    TemperRank {
        min_level: 10,
        price: 1_000,
    },
    TemperRank {
        min_level: 25,
        price: 6_000,
    },
    TemperRank {
        min_level: 40,
        price: 30_000,
    },
    TemperRank {
        min_level: 55,
        price: 120_000,
    },
    TemperRank {
        min_level: 70,
        price: 400_000,
    },
    TemperRank {
        min_level: 80,
        price: 1_000_000,
    },
    TemperRank {
        min_level: 90,
        price: 2_500_000,
    },
    TemperRank {
        min_level: 100,
        price: 6_000_000,
    },
];

/// The highest temper a slot can carry.
pub const TEMPER_MAX: u8 = TEMPER_RANKS.len() as u8;

/// The rank after `current`, if there is one.
pub fn next_temper(current: u8) -> Option<&'static TemperRank> {
    TEMPER_RANKS.get(current as usize)
}

/// A slot's position in `Slot::WEARABLE`, which is how tempers are stored.
pub fn slot_index(slot: Slot) -> usize {
    Slot::WEARABLE
        .iter()
        .position(|s| *s == slot)
        .expect("every slot is wearable")
}

/// What a temper of `rank` adds on top of `mods`: a percentage of each stat,
/// rounded down, so an untempered slot (or an empty one) adds nothing.
pub fn temper_bonus(mods: StatMods, rank: u8) -> StatMods {
    let pct = TEMPER_PCT_PER_RANK * rank.min(TEMPER_MAX) as i32;
    StatMods {
        attack: mods.attack * pct / 100,
        max_hp: mods.max_hp * pct / 100,
        armor: mods.armor * pct / 100,
    }
}

/// One rung of the patronage ladder: the lifetime total given to reach it and
/// the title it confers.
#[derive(Clone, Copy, Debug)]
pub struct PatronTier {
    pub total: i64,
    pub title: &'static str,
}

/// The patronage ladder. Each tier is ten times the last, ending far past
/// anything else in the game costs.
pub const PATRON_TIERS: [PatronTier; 5] = [
    PatronTier {
        total: 10_000,
        title: "Friend of Embergate",
    },
    PatronTier {
        total: 100_000,
        title: "Patron of Embergate",
    },
    PatronTier {
        total: 1_000_000,
        title: "Benefactor of Embergate",
    },
    PatronTier {
        total: 10_000_000,
        title: "Pillar of Embergate",
    },
    PatronTier {
        total: 100_000_000,
        title: "Golden Hand of Embergate",
    },
];

/// The next tier a patron with `given` lifetime gold has yet to reach.
pub fn next_patron_tier(given: i64) -> Option<&'static PatronTier> {
    PATRON_TIERS.iter().find(|t| t.total > given)
}

/// How many tiers `given` lifetime gold has reached.
pub fn patron_tiers_reached(given: i64) -> usize {
    PATRON_TIERS.iter().filter(|t| t.total <= given).count()
}

#[cfg(test)]
#[path = "services_test.rs"]
mod services_test;
