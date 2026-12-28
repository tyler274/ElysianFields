//! G146 E2E coverage for `ef-mtg-card-factory`: mana-value conservation,
//! checked pip overflow, and creature stat validation bounds.

#![forbid(unsafe_code)]

use ef_mtg_card_factory::{
    ManaPipBreakdown, sum_mana_value_checked_pure, validate_creature_stats_pure,
    validate_mana_value_conservation_pure, validate_unique_card_ids,
};

#[test]
fn card_factory_mana_stats_and_id_bounds_fail_closed() {
    let overflow = ManaPipBreakdown {
        white: u32::MAX,
        blue: 1,
        black: 0,
        red: 0,
        green: 0,
        colorless: 0,
        generic: 0,
    };
    assert_eq!(sum_mana_value_checked_pure(overflow), None);

    let valid = ManaPipBreakdown {
        white: 1,
        blue: 1,
        black: 0,
        red: 0,
        green: 0,
        colorless: 0,
        generic: 2,
    };
    assert_eq!(sum_mana_value_checked_pure(valid), Some(4));
    assert!(validate_mana_value_conservation_pure(valid, 4));
    assert!(!validate_mana_value_conservation_pure(valid, 5));
    assert!(validate_creature_stats_pure(2, 3));
    assert!(validate_unique_card_ids(&["a", "b", "c"]).is_ok());
    assert!(validate_unique_card_ids(&["a", "b", "a"]).is_err());
}
