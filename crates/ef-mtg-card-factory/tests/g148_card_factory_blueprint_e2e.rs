//! Deterministic E2E tests for `ef-mtg-card-factory` blueprint integrity and bounds.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_card_factory::{
    CardFactoryBoundsError, MAX_CREATURE_STAT, MAX_TOTAL_MANA_VALUE, MIN_CREATURE_STAT,
    ManaPipBreakdown, canonical_showcase_batch, check_engine_binding_health,
    clamp_creature_stats_pure, compile_universal_card_batch, compile_universal_card_batch_showcase,
    prioritize_outliers, sum_mana_value_checked_pure, validate_creature_stats,
    validate_mana_pip_breakdown, validate_mana_value_conservation_pure, validate_unique_card_ids,
};

fn has_balanced_braces(text: &str) -> bool {
    let mut depth = 0i32;
    for ch in text.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0
}

#[test]
fn showcase_blueprints_have_valid_names_costs_types_and_unique_test_ids() {
    let batch = canonical_showcase_batch();
    assert!(!batch.is_empty());

    let mut seen_names = BTreeSet::new();
    for card in &batch {
        assert!(!card.card_name.trim().is_empty(), "empty card_name");
        assert!(!card.set_code.trim().is_empty(), "empty set_code");
        assert!(!card.type_line.trim().is_empty(), "empty type_line");
        assert!(
            seen_names.insert(card.card_name.trim()),
            "duplicate card_name: {}",
            card.card_name
        );
        if let Some(cost) = card.mana_cost.as_deref() {
            assert!(
                !cost.trim().is_empty(),
                "empty mana_cost for {}",
                card.card_name
            );
            assert!(
                has_balanced_braces(cost),
                "unbalanced braces in mana_cost for {}: {cost}",
                card.card_name
            );
        }
    }

    let report_a = compile_universal_card_batch(&batch);
    let report_b = compile_universal_card_batch_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.report_hash, report_b.report_hash);
    assert_eq!(
        report_a.full_coverage_count + report_a.partial_coverage_count + report_a.outlier_count,
        report_a.total_cards
    );

    let test_ids: Vec<&str> = report_a
        .specs
        .iter()
        .map(|s| s.generated_test_name.as_str())
        .collect();
    assert_eq!(
        validate_unique_card_ids(&test_ids),
        Ok(report_a.total_cards)
    );
}

#[test]
fn stat_mana_and_id_validators_fail_closed_and_conserve() {
    let valid_pips = ManaPipBreakdown {
        white: 1,
        blue: 1,
        black: 0,
        red: 1,
        green: 0,
        colorless: 1,
        generic: 2,
    };
    assert_eq!(sum_mana_value_checked_pure(valid_pips), Some(6));
    assert!(validate_mana_value_conservation_pure(valid_pips, 6));
    assert!(!validate_mana_value_conservation_pure(valid_pips, 5));
    assert_eq!(validate_mana_pip_breakdown(valid_pips, 6), Ok(6));
    assert_eq!(
        validate_mana_pip_breakdown(valid_pips, 5),
        Err(CardFactoryBoundsError::ManaValueMismatch {
            expected: 5,
            computed: 6,
        })
    );

    let overflowing_pips = ManaPipBreakdown {
        white: u32::MAX,
        generic: 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(sum_mana_value_checked_pure(overflowing_pips), None);
    assert_eq!(
        validate_mana_pip_breakdown(overflowing_pips, u32::MAX),
        Err(CardFactoryBoundsError::ManaValueOverflow)
    );

    let over_cap = ManaPipBreakdown {
        generic: MAX_TOTAL_MANA_VALUE + 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(
        validate_mana_pip_breakdown(over_cap, MAX_TOTAL_MANA_VALUE + 1),
        Err(CardFactoryBoundsError::ManaValueExceedsCap {
            mana_value: MAX_TOTAL_MANA_VALUE + 1,
            max_allowed: MAX_TOTAL_MANA_VALUE,
        })
    );

    let clamped = clamp_creature_stats_pure(MIN_CREATURE_STAT - 50, MAX_CREATURE_STAT + 50);
    assert_eq!(clamped.power, MIN_CREATURE_STAT);
    assert_eq!(clamped.toughness, MAX_CREATURE_STAT);
    assert!(validate_creature_stats(clamped.power, clamped.toughness).is_ok());
    assert_eq!(
        validate_creature_stats(MAX_CREATURE_STAT + 1, 2),
        Err(CardFactoryBoundsError::StatOutOfBounds {
            power: MAX_CREATURE_STAT + 1,
            toughness: 2,
        })
    );

    assert_eq!(
        validate_unique_card_ids(&["card_a", "   "]),
        Err(CardFactoryBoundsError::EmptyCardId)
    );
    assert_eq!(
        validate_unique_card_ids(&["card_a", "card_b", "card_a"]),
        Err(CardFactoryBoundsError::DuplicateCardId {
            card_id: "card_a".to_owned(),
        })
    );
}

#[test]
fn prioritized_outlier_worklist_and_health_check_are_deterministic() {
    let health = check_engine_binding_health();
    assert!(health.mechanics_all_passed);
    assert!(health.subgame_bridge_ready);

    let report = compile_universal_card_batch_showcase();
    let tasks_a = prioritize_outliers(&report);
    let tasks_b = prioritize_outliers(&report);
    assert_eq!(tasks_a, tasks_b);
    for pair in tasks_a.windows(2) {
        assert!(
            (pair[0].priority, pair[0].card_name.as_str())
                <= (pair[1].priority, pair[1].card_name.as_str())
        );
    }
}
