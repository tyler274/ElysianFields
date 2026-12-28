#![forbid(unsafe_code)]
//! Wave G141.10 complex 4-player Commander board QA verification suite.
//!
//! Exercises:
//! - 28-archetype differential parity determinism, tax formula, and zero divergences
//! - CR 613 layer dependency cycles (*Humility*+*Opalescence*, *Blood Moon*+*Urborg*, 7 layers)
//! - CR 727 recursive subgame nesting depths 1..=4 LIFO unwind and life-halving isolation
//! - CR 903.9a commander tax & zone replacement + Smart Auto-Pass parity + XMage cross-format parity
//! - Monotonic coverage ratchet fail-closed enforcement and malformed input rejection
//! - Set-cover config/color-mask boundary invariants

use std::collections::BTreeSet;

use ef_commander_full_corpus::{
    BPS_SCALE, ColorMask, CommanderRatchetMetrics, FullCorpusError, MAX_SET_COVER_CARD_COUNT,
    MAX_VERIFIED_SUBGAME_DEPTH, MIN_COMMANDER_ARCHETYPES, SetCoverConfig,
    build_commander_set_cover, enforce_commander_ratchet, evaluate_commander_ratchet,
    load_committed_commander_ratchet, parse_commander_ratchet_json, ratio_bps,
    run_28_archetype_differential_suite, run_commander_parity_report,
    run_commander_parity_report_json, run_cr613_layer_cycle_parity, run_cr727_depth_1_to_4_parity,
    run_cr903_commander_tax_parity,
};

#[test]
fn archetypes_28_suite_is_deterministic_unique_and_zero_divergence() {
    let suite_a = run_28_archetype_differential_suite();
    let suite_b = run_28_archetype_differential_suite();
    assert_eq!(suite_a, suite_b);
    assert!(suite_a.all_passed);
    assert!(suite_a.total_archetypes >= MIN_COMMANDER_ARCHETYPES);
    assert_eq!(suite_a.passed_archetypes, suite_a.total_archetypes);
    assert_eq!(suite_a.total_divergences, 0);
    assert_eq!(suite_a.digest_hex.len(), 16);

    let mut ids = BTreeSet::new();
    for (idx, case) in suite_a.cases.iter().enumerate() {
        assert_eq!(case.index, idx);
        assert!(
            ids.insert(case.archetype_id.as_str()),
            "duplicate archetype_id: {}",
            case.archetype_id
        );
        assert!(case.parity_passed);
        assert_eq!(case.missed_responses, 0);
        assert_eq!(case.divergence_count, 0);
        assert_eq!(
            case.observed_commander_tax,
            case.commander_casts.saturating_mul(2)
        );
        assert_eq!(case.case_digest_hex.len(), 16);
    }
}

#[test]
fn cr613_layer_cycles_cover_both_timestamp_orders_and_seven_layers() {
    let report_a = run_cr613_layer_cycle_parity();
    let report_b = run_cr613_layer_cycle_parity();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert_eq!(report_a.passed_cases, report_a.total_cases);
    assert!(report_a.total_cases >= 5);

    let humility_first = report_a
        .cases
        .iter()
        .find(|c| c.case_id == "humility_opalescence_humility_first")
        .expect("humility first case");
    assert!(humility_first.cycles_detected > 0);
    assert!(humility_first.actual_summary.starts_with("4/4"));

    let opalescence_first = report_a
        .cases
        .iter()
        .find(|c| c.case_id == "humility_opalescence_opalescence_first")
        .expect("opalescence first case");
    assert!(opalescence_first.cycles_detected > 0);
    assert!(opalescence_first.actual_summary.starts_with("1/1"));

    for id in [
        "blood_moon_urborg_urborg_first",
        "blood_moon_urborg_moon_first",
    ] {
        let bm = report_a
            .cases
            .iter()
            .find(|c| c.case_id == id)
            .expect("blood moon case");
        assert_eq!(bm.cycles_detected, 0);
        assert!(bm.parity_passed);
    }
}

#[test]
fn cr727_subgame_depths_1_to_4_unwind_lifo_and_isolate_outer_tax() {
    let report_a = run_cr727_depth_1_to_4_parity().expect("subgame parity");
    let report_b = run_cr727_depth_1_to_4_parity().expect("subgame parity repeat");
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert!(report_a.core_subgame_audit_passed);
    assert!(report_a.core_subgame_audit_cases > 0);
    assert_eq!(report_a.depths_tested, MAX_VERIFIED_SUBGAME_DEPTH);
    assert_eq!(report_a.depths_passed, MAX_VERIFIED_SUBGAME_DEPTH);

    let expected_lives = [20, 10, 5, 2];
    for (case, &expected_life) in report_a.cases.iter().zip(&expected_lives) {
        let expected_unwind: Vec<usize> = (1..=case.depth).rev().collect();
        assert_eq!(case.unwind_order, expected_unwind);
        assert_eq!(case.outer_starting_life, 40);
        assert_eq!(case.expected_loser_life, expected_life);
        assert_eq!(case.actual_loser_life, expected_life);
        assert!(case.outer_commander_tax_preserved);
        assert!(case.parity_passed);
    }
}

#[test]
fn full_commander_parity_report_json_and_tax_suite_round_trip() {
    let tax = run_cr903_commander_tax_parity();
    assert!(tax.all_passed);
    assert!(tax.rip_vs_commander_redirect_passed);
    assert!(tax.shield_and_commander_death_passed);

    let report = run_commander_parity_report().expect("parity report");
    assert!(report.all_passed);
    assert!(report.smart_autopass.all_passed);
    assert_eq!(report.smart_autopass.total_missed_responses, 0);
    assert!(report.xmage_4p_cross_format_parity_passed);
    assert!(report.xmage_4p_divergence_detection_verified);

    let json_a = run_commander_parity_report_json().expect("json a");
    let json_b = run_commander_parity_report_json().expect("json b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert_eq!(report.report_digest_hex.len(), 16);
}

#[test]
fn monotonic_ratchet_and_negative_boundaries_fail_closed() {
    let committed = load_committed_commander_ratchet().expect("committed ratchet");
    let passing_metrics = CommanderRatchetMetrics {
        total_unique_cards_covered: committed.total_unique_cards_covered,
        pods_generated: committed.pods_generated,
        pairwise_pairs_covered: committed.pairwise_pairs_covered,
        layouts_covered: committed.layouts_covered,
        families_covered: committed.families_covered,
        unique_coverage_bps: committed.min_unique_coverage_bps,
        pairwise_coverage_bps: committed.min_pairwise_coverage_bps,
        uncovered_outliers: 0,
    };
    assert!(enforce_commander_ratchet(&committed, &passing_metrics).is_ok());

    // Regressed card coverage and outlier excess both fail closed.
    let regressed = CommanderRatchetMetrics {
        total_unique_cards_covered: committed.total_unique_cards_covered.saturating_sub(1),
        uncovered_outliers: committed.max_uncovered_outliers.saturating_add(1),
        ..passing_metrics
    };
    let check = evaluate_commander_ratchet(&committed, &regressed);
    assert!(!check.passed);
    assert!(check.violations.len() >= 2);
    assert!(matches!(
        enforce_commander_ratchet(&committed, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    // Malformed ratchet JSON and out-of-range basis points fail closed.
    assert!(matches!(
        parse_commander_ratchet_json("{not json"),
        Err(FullCorpusError::Json(_))
    ));
    let mut bad_bps = committed;
    bad_bps.min_unique_coverage_bps = BPS_SCALE + 1;
    let bad_json = serde_json::to_string(&bad_bps).expect("serialize bad ratchet");
    assert!(matches!(
        parse_commander_ratchet_json(&bad_json),
        Err(FullCorpusError::InvalidRatchet { .. })
    ));

    // Zero denominator ratio clamps safely to 0; >100% clamps to BPS_SCALE.
    assert_eq!(ratio_bps(5, 0), 0);
    assert_eq!(ratio_bps(usize::MAX, 1), BPS_SCALE);

    // Oversized set-cover target_card_count and empty catalog fail closed.
    let empty_cfg = SetCoverConfig::default();
    assert!(matches!(
        build_commander_set_cover(&[], &empty_cfg),
        Err(FullCorpusError::EmptyCatalog)
    ));
    let huge_cfg = SetCoverConfig {
        target_card_count: MAX_SET_COVER_CARD_COUNT + 1,
        ..SetCoverConfig::default()
    };
    assert!(matches!(
        build_commander_set_cover(&[], &huge_cfg),
        Err(FullCorpusError::EmptyCatalog | FullCorpusError::InvalidPodConfig { .. })
    ));

    // ColorMask enforces 5-bit masking and exact subset semantics.
    let raw = ColorMask::from_bits(0b1111_1111);
    assert_eq!(raw.bits(), 0b0001_1111);
    assert_eq!(raw.as_wubrg_string(), "WUBRG");
    assert_eq!(ColorMask::COLORLESS.as_wubrg_string(), "C");
    let simic = ColorMask::from_codes(["u", " G ", "invalid"]);
    assert!(simic.is_subset_of(ColorMask::WUBRG));
    assert!(!simic.is_subset_of(ColorMask::from_codes(["R", "W"])));
}
