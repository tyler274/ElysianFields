//! G143.9 QA regression tests for `ef-mtg-card-factory` covering:
//! - Pure-integer creature stat clamping, mana-value overflow/conservation, and unique IDs.
//! - Canonical showcase compilation covering all 12 `MechanicBindingKind` families,
//!   engine binding health, and deterministic batch digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_card_factory::{
    CardFactoryBoundsError, MAX_CREATURE_STAT, MAX_TOTAL_MANA_VALUE, MIN_CREATURE_STAT,
    ManaPipBreakdown, MechanicBindingKind, canonical_showcase_batch, check_engine_binding_health,
    clamp_creature_stat_pure, clamp_creature_stats_pure, compile_universal_card_batch,
    prioritize_outliers, sum_mana_value_checked_pure, validate_mana_value_conservation_pure,
    validate_unique_card_ids,
};

#[test]
fn stat_clamping_mana_conservation_and_unique_card_ids() {
    assert_eq!(clamp_creature_stat_pure(i32::MIN), MIN_CREATURE_STAT);
    assert_eq!(clamp_creature_stat_pure(i32::MAX), MAX_CREATURE_STAT);
    assert_eq!(clamp_creature_stat_pure(3), 3);

    let clamped = clamp_creature_stats_pure(i32::MAX, i32::MIN);
    assert_eq!(clamped.power, MAX_CREATURE_STAT);
    assert_eq!(clamped.toughness, MIN_CREATURE_STAT);

    let pips = ManaPipBreakdown {
        white: 1,
        blue: 1,
        black: 0,
        red: 1,
        green: 0,
        colorless: 1,
        generic: 2,
    };
    assert_eq!(sum_mana_value_checked_pure(pips), Some(6));
    assert!(validate_mana_value_conservation_pure(pips, 6));
    assert!(!validate_mana_value_conservation_pure(pips, 5));

    let overflow_pips = ManaPipBreakdown {
        generic: u32::MAX,
        white: 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(sum_mana_value_checked_pure(overflow_pips), None);
    let over_cap = ManaPipBreakdown {
        generic: MAX_TOTAL_MANA_VALUE + 1,
        ..ManaPipBreakdown::default()
    };
    assert!(!validate_mana_value_conservation_pure(
        over_cap,
        MAX_TOTAL_MANA_VALUE + 1
    ));

    assert_eq!(validate_unique_card_ids(&[]), Ok(0));
    assert_eq!(validate_unique_card_ids(&["a", "b", "c"]), Ok(3));
    assert_eq!(
        validate_unique_card_ids(&["   "]),
        Err(CardFactoryBoundsError::EmptyCardId)
    );
    assert_eq!(
        validate_unique_card_ids(&["a", "b", "a"]),
        Err(CardFactoryBoundsError::DuplicateCardId {
            card_id: "a".to_owned(),
        })
    );
}

#[test]
fn showcase_batch_covers_all_twelve_bindings_deterministically() {
    let batch = canonical_showcase_batch();
    let r1 = compile_universal_card_batch(&batch);
    let r2 = compile_universal_card_batch(&batch);
    assert_eq!(r1, r2);
    assert_eq!(r1.report_hash, r2.report_hash);
    assert_eq!(r1.total_cards, batch.len());

    let health = check_engine_binding_health();
    assert!(health.mechanics_all_passed);
    assert!(health.mechanics_checks_total > 0);
    assert!(health.subgame_bridge_ready);

    let covered: BTreeSet<MechanicBindingKind> =
        r1.covered_mechanic_families.iter().copied().collect();
    assert_eq!(covered.len(), 12);

    let outliers = prioritize_outliers(&r1);
    for task in &outliers {
        assert!(task.card_name.is_ascii());
    }
}
