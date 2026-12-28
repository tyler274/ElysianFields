//! G143.13 QA regression tests for `ef-divergent-universe-equations` covering:
//! - Equation activation thresholds (`2/1`, `4/2`, `6/3`), blessing cap clamping,
//!   and bounded synergy multipliers.
//! - Extraction scaling overflow guards (`u8::MAX`, `u16::MAX`, `u64::MAX`) and
//!   starter/learned-design retention on failed extraction.
//! - Deterministic `run_divergent_universe_showcase` and JSON digest parity.

#![forbid(unsafe_code)]

use ef_divergent_universe_equations::{
    BASE_BPS, DEFAULT_PATH_BLESSING_CAP, EquationTierThreshold, ExtractionCarryoverLedger,
    ExtractionOutcomeKind, HARD_PATH_BLESSING_CAP, MAX_HAZARD_MULTIPLIER_BPS,
    MAX_REWARD_MULTIPLIER_BPS, add_blessing_clamped_pure, clamp_blessing_count_pure,
    compute_equation_synergy_bps_pure, compute_extraction_scaling, effective_blessing_cap_pure,
    evaluate_equation_bounds, highest_equation_tier_pure, is_equation_active_pure,
    run_divergent_universe_showcase, run_divergent_universe_showcase_json,
    settle_extraction_outcome,
};

#[test]
fn equation_thresholds_blessing_caps_and_synergy_bounds_hold() {
    assert_eq!(effective_blessing_cap_pure(u8::MAX), HARD_PATH_BLESSING_CAP);
    assert_eq!(
        clamp_blessing_count_pure(u8::MAX, DEFAULT_PATH_BLESSING_CAP),
        DEFAULT_PATH_BLESSING_CAP
    );

    let (next, applied) = add_blessing_clamped_pure(15, 10, DEFAULT_PATH_BLESSING_CAP);
    assert_eq!(next, DEFAULT_PATH_BLESSING_CAP);
    assert_eq!(applied, 1);

    assert!(!is_equation_active_pure(
        1,
        1,
        EquationTierThreshold::TIER_1
    ));
    assert!(is_equation_active_pure(2, 1, EquationTierThreshold::TIER_1));
    assert_eq!(highest_equation_tier_pure(1, 5), 0);
    assert_eq!(highest_equation_tier_pure(2, 1), 1);
    assert_eq!(highest_equation_tier_pure(4, 2), 2);
    assert_eq!(highest_equation_tier_pure(6, 3), 3);

    let mult = compute_equation_synergy_bps_pure(u8::MAX, u8::MAX, DEFAULT_PATH_BLESSING_CAP);
    assert!((BASE_BPS..=MAX_REWARD_MULTIPLIER_BPS).contains(&mult));

    let rep_a = evaluate_equation_bounds(6, 3, DEFAULT_PATH_BLESSING_CAP);
    let rep_b = evaluate_equation_bounds(6, 3, DEFAULT_PATH_BLESSING_CAP);
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.active_tier, 3);
    assert_eq!(rep_a.digest, rep_b.digest);
}

#[test]
fn extraction_scaling_clamps_extremes_and_preserves_starters_on_failure() {
    let extreme = compute_extraction_scaling(u8::MAX, u16::MAX, u16::MAX, u64::MAX);
    assert_eq!(extreme.reward_multiplier_bps, MAX_REWARD_MULTIPLIER_BPS);
    assert_eq!(extreme.hazard_multiplier_bps, MAX_HAZARD_MULTIPLIER_BPS);

    let ledger = ExtractionCarryoverLedger {
        starter_decks_count: 1,
        learned_design_mask: 0b0111,
        banked_materials: 120,
        banked_gem_shards: 200,
        pending_raid_materials: 55,
        forfeited_raid_materials: 0,
        extracted_runs: 0,
        failed_runs: 0,
    };
    let failed = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Failed, 99);
    assert_eq!(failed.starter_decks_count, 1);
    assert_eq!(failed.learned_design_mask, 0b0111);
    assert_eq!(failed.banked_materials, 120);
    assert_eq!(failed.banked_gem_shards, 200);
    assert_eq!(failed.pending_raid_materials, 0);
    assert_eq!(failed.forfeited_raid_materials, 55);
    assert_eq!(failed.failed_runs, 1);

    let succeeded = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Extracted, 40);
    assert_eq!(succeeded.banked_materials, 175);
    assert_eq!(succeeded.banked_gem_shards, 240);
    assert_eq!(succeeded.pending_raid_materials, 0);
    assert_eq!(succeeded.extracted_runs, 1);
}

#[test]
fn du_equations_showcase_is_deterministic() {
    let r1 = run_divergent_universe_showcase();
    let r2 = run_divergent_universe_showcase();
    assert_eq!(r1, r2);

    let j1 = run_divergent_universe_showcase_json().expect("json 1");
    let j2 = run_divergent_universe_showcase_json().expect("json 2");
    assert_eq!(j1, j2);
}
