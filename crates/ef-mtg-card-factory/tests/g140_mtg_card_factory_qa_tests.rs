#![forbid(unsafe_code)]

use ef_mtg_card_factory::{
    CARD_FACTORY_BOUNDS_KANI_HARNESS_COUNT, CardBlueprintInput, CardFactoryBoundsError,
    CoverageTier, CreatureStatsInt, MAX_CREATURE_STAT, MAX_TOTAL_MANA_VALUE, MIN_CREATURE_STAT,
    ManaPipBreakdown, OutlierPriority, canonical_showcase_batch, check_engine_binding_health,
    clamp_creature_stat_pure, clamp_creature_stats_pure, compile_universal_card_batch,
    compile_universal_card_batch_showcase, prioritize_outliers, sum_mana_value_checked_pure,
    validate_creature_stats, validate_creature_stats_pure, validate_mana_pip_breakdown,
    validate_mana_value_conservation_pure, validate_unique_card_ids,
};
use ef_mtg_oracle::CardLayout;

#[test]
fn mana_pip_bounds_overflow_stat_clamping_and_id_validation() {
    assert_eq!(CARD_FACTORY_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Exact cap passes; cap + 1 fails; mismatch fails when within cap.
    let exact_cap = ManaPipBreakdown {
        white: 10,
        blue: 10,
        black: 10,
        red: 10,
        green: 10,
        colorless: 10,
        generic: MAX_TOTAL_MANA_VALUE - 60,
    };
    assert_eq!(
        sum_mana_value_checked_pure(exact_cap),
        Some(MAX_TOTAL_MANA_VALUE)
    );
    assert!(validate_mana_value_conservation_pure(
        exact_cap,
        MAX_TOTAL_MANA_VALUE
    ));
    assert!(!validate_mana_value_conservation_pure(
        exact_cap,
        MAX_TOTAL_MANA_VALUE + 1
    ));
    assert_eq!(
        validate_mana_pip_breakdown(exact_cap, MAX_TOTAL_MANA_VALUE),
        Ok(MAX_TOTAL_MANA_VALUE)
    );

    // Overflow detected across each bucket added onto white = u32::MAX.
    for bucket in [
        ManaPipBreakdown {
            white: u32::MAX,
            blue: 1,
            ..Default::default()
        },
        ManaPipBreakdown {
            white: u32::MAX,
            black: 1,
            ..Default::default()
        },
        ManaPipBreakdown {
            white: u32::MAX,
            red: 1,
            ..Default::default()
        },
        ManaPipBreakdown {
            white: u32::MAX,
            green: 1,
            ..Default::default()
        },
        ManaPipBreakdown {
            white: u32::MAX,
            colorless: 1,
            ..Default::default()
        },
        ManaPipBreakdown {
            white: u32::MAX,
            generic: 1,
            ..Default::default()
        },
    ] {
        assert_eq!(sum_mana_value_checked_pure(bucket), None);
        assert!(!validate_mana_value_conservation_pure(bucket, 0));
        assert_eq!(
            validate_mana_pip_breakdown(bucket, 0),
            Err(CardFactoryBoundsError::ManaValueOverflow)
        );
    }

    // Creature stat exact boundaries and clamp idempotence.
    assert_eq!(
        clamp_creature_stat_pure(MIN_CREATURE_STAT),
        MIN_CREATURE_STAT
    );
    assert_eq!(
        clamp_creature_stat_pure(MIN_CREATURE_STAT - 1),
        MIN_CREATURE_STAT
    );
    assert_eq!(
        clamp_creature_stat_pure(MAX_CREATURE_STAT),
        MAX_CREATURE_STAT
    );
    assert_eq!(
        clamp_creature_stat_pure(MAX_CREATURE_STAT + 1),
        MAX_CREATURE_STAT
    );
    assert!(validate_creature_stats_pure(
        MIN_CREATURE_STAT,
        MAX_CREATURE_STAT
    ));
    assert!(!validate_creature_stats_pure(MIN_CREATURE_STAT - 1, 0));
    assert!(!validate_creature_stats_pure(0, MAX_CREATURE_STAT + 1));

    let clamped = clamp_creature_stats_pure(i32::MIN, i32::MAX);
    assert_eq!(
        clamped,
        clamp_creature_stats_pure(clamped.power, clamped.toughness)
    );
    assert_eq!(
        validate_creature_stats(MIN_CREATURE_STAT, MAX_CREATURE_STAT),
        Ok(CreatureStatsInt {
            power: MIN_CREATURE_STAT,
            toughness: MAX_CREATURE_STAT,
        })
    );
    assert_eq!(
        validate_creature_stats(MIN_CREATURE_STAT - 1, 2),
        Err(CardFactoryBoundsError::StatOutOfBounds {
            power: MIN_CREATURE_STAT - 1,
            toughness: 2,
        })
    );

    // Unique card ID validation trims whitespace and rejects empty/duplicate IDs.
    assert_eq!(validate_unique_card_ids(&[]), Ok(0));
    assert_eq!(
        validate_unique_card_ids(&["", "\t\n "]),
        Err(CardFactoryBoundsError::EmptyCardId)
    );
    assert_eq!(
        validate_unique_card_ids(&[" id-1 ", "id-1"]),
        Err(CardFactoryBoundsError::DuplicateCardId {
            card_id: "id-1".to_owned(),
        })
    );
    assert_eq!(validate_unique_card_ids(&["a", "b", "c"]), Ok(3));
}

#[test]
fn empty_batch_coverage_accounting_engine_health_and_outlier_worklist() {
    let empty = compile_universal_card_batch(&[]);
    assert_eq!(empty.total_cards, 0);
    assert_eq!(empty.full_coverage_count, 0);
    assert_eq!(empty.partial_coverage_count, 0);
    assert_eq!(empty.outlier_count, 0);
    assert_eq!(empty.full_coverage_pct, 100.0);
    assert_eq!(empty.compiled_or_partial_pct, 100.0);
    assert!(empty.specs.is_empty());
    assert!(prioritize_outliers(&empty).is_empty());

    let health = check_engine_binding_health();
    assert!(health.mechanics_checks_total > 0);
    assert!(health.mechanics_all_passed);
    assert!(health.subgame_bridge_ready);

    let report = compile_universal_card_batch_showcase();
    assert_eq!(
        report.full_coverage_count + report.partial_coverage_count + report.outlier_count,
        report.total_cards
    );
    assert_eq!(report.specs.len(), report.total_cards);
    assert!(report.full_coverage_pct >= 0.0 && report.full_coverage_pct <= 100.0);
    assert!(report.compiled_or_partial_pct >= report.full_coverage_pct);
    assert!(report.compiled_or_partial_pct <= 100.0);

    let tasks = prioritize_outliers(&report);
    assert!(!tasks.is_empty());
    for pair in tasks.windows(2) {
        let lhs = (pair[0].priority, pair[0].card_name.as_str());
        let rhs = (pair[1].priority, pair[1].card_name.as_str());
        assert!(
            lhs <= rhs,
            "outlier tasks must be sorted by (priority, card_name)"
        );
    }
    for task in &tasks {
        assert!(!task.missing_mechanics.is_empty());
        assert!(!task.cr_refs.is_empty());
        assert!(!task.suggested_crate.is_empty());
        assert!(task.priority.as_str().is_ascii());
    }
    assert!(
        tasks
            .iter()
            .any(|t| t.priority == OutlierPriority::P0RulesPrimitive)
    );
    assert!(
        tasks
            .iter()
            .any(|t| t.priority == OutlierPriority::P1ReplacementOrLayer)
    );
    assert!(
        tasks
            .iter()
            .any(|t| t.priority == OutlierPriority::P2SubgameOrRecursive)
    );
    assert!(
        report
            .specs
            .iter()
            .any(|s| s.coverage_tier == CoverageTier::FullExecutable)
    );
}

#[test]
fn deterministic_report_hash_sensitivity_and_json_roundtrip() {
    let r1 = compile_universal_card_batch_showcase();
    let r2 = compile_universal_card_batch_showcase();
    assert_eq!(r1.report_hash, r2.report_hash);
    assert_eq!(r1.specs, r2.specs);
    assert_eq!(r1.covered_mechanic_families, r2.covered_mechanic_families);

    let mut modified = canonical_showcase_batch();
    modified.push(CardBlueprintInput {
        card_name: "Solarium Beacon".to_owned(),
        set_code: "QA1".to_owned(),
        type_line: "Artifact".to_owned(),
        mana_cost: Some("{1}".to_owned()),
        oracle_text: "{T}: Add {C}.".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    });
    let r3 = compile_universal_card_batch(&modified);
    assert_ne!(r1.report_hash, r3.report_hash);
    assert_eq!(r3.total_cards, r1.total_cards + 1);

    let json = serde_json::to_string(&r1).expect("serialize batch report");
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
    let roundtrip: ef_mtg_card_factory::UniversalCardBatchReport =
        serde_json::from_str(&json).expect("deserialize batch report");
    assert_eq!(roundtrip.report_hash, r1.report_hash);
    assert_eq!(roundtrip.total_cards, r1.total_cards);
    assert_eq!(roundtrip.specs, r1.specs);
}
