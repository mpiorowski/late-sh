use super::*;

#[test]
fn temper_ranks_climb_in_both_level_and_price() {
    for pair in TEMPER_RANKS.windows(2) {
        assert!(pair[1].min_level > pair[0].min_level);
        assert!(pair[1].price > pair[0].price);
    }
    assert!(
        TEMPER_RANKS.last().unwrap().min_level <= 100,
        "the cap is reachable"
    );
}

#[test]
fn a_full_temper_is_a_sharpening_not_a_new_kit() {
    // The top temper must stay well under a realm tier's worth of gear, so it
    // never replaces the hunt for the next piece.
    let full = TEMPER_PCT_PER_RANK * TEMPER_MAX as i32;
    assert!(full <= 20, "a maxed slot adds {full}%");
    let mods = StatMods {
        attack: 100,
        max_hp: 250,
        armor: 40,
    };
    let b = temper_bonus(mods, TEMPER_MAX);
    assert_eq!((b.attack, b.max_hp, b.armor), (16, 40, 6));
    let none = temper_bonus(mods, 0);
    assert_eq!((none.attack, none.max_hp, none.armor), (0, 0, 0));
}

#[test]
fn the_late_game_temper_bill_runs_into_the_tens_of_millions() {
    // The point of the sink: an Archipelago character earning on the order
    // of a thousand gold a kill still has something to save for.
    let per_slot: i64 = TEMPER_RANKS.iter().map(|r| r.price).sum();
    let all = per_slot * Slot::WEARABLE.len() as i64;
    assert!(all >= 50_000_000, "a full temper costs {all}");
}

#[test]
fn next_temper_walks_the_ladder_and_stops_at_the_top() {
    assert_eq!(next_temper(0).unwrap().price, TEMPER_RANKS[0].price);
    assert!(next_temper(TEMPER_MAX).is_none());
}

#[test]
fn every_wearable_slot_has_a_temper_index() {
    for (i, slot) in Slot::WEARABLE.iter().enumerate() {
        assert_eq!(slot_index(*slot), i);
    }
}

#[test]
fn patronage_tiers_are_reached_in_order() {
    assert_eq!(patron_tiers_reached(0), 0);
    assert_eq!(next_patron_tier(0).unwrap().total, 10_000);
    assert_eq!(patron_tiers_reached(10_000), 1);
    assert_eq!(next_patron_tier(10_000).unwrap().total, 100_000);
    assert_eq!(patron_tiers_reached(i64::MAX), PATRON_TIERS.len());
    assert!(next_patron_tier(i64::MAX).is_none());
    for pair in PATRON_TIERS.windows(2) {
        assert!(pair[1].total > pair[0].total);
    }
}
