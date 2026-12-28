#![forbid(unsafe_code)]
//! Audit QA tests for `ef-divergent-universe-equations` equation caps,
//! extraction scaling bounds, starter/design protection, and digest determinism.

use ef_divergent_universe_equations::{
    BASE_BPS, ExtractionCarryoverLedger, ExtractionOutcomeKind, HARD_PATH_BLESSING_CAP,
    MAX_HAZARD_MULTIPLIER_BPS, MAX_REWARD_MULTIPLIER_BPS, MAX_SCALING_ASCENSION, ReplayDigest,
    add_blessing_clamped_pure, clamp_blessing_count_pure, compute_equation_synergy_bps_pure,
    compute_extraction_scaling, evaluate_equation_bounds, highest_equation_tier_pure,
    settle_extraction_outcome,
};

#[test]
fn equation_thresholds_blessing_caps_and_scaling_remain_bounded() {
    assert_eq!(
        clamp_blessing_count_pure(u8::MAX, u8::MAX),
        HARD_PATH_BLESSING_CAP
    );
    assert_eq!(highest_equation_tier_pure(1, 3), 0);
    assert_eq!(highest_equation_tier_pure(2, 1), 1);
    assert_eq!(highest_equation_tier_pure(4, 2), 2);
    assert_eq!(highest_equation_tier_pure(6, 3), 3);

    let (next, applied) = add_blessing_clamped_pure(30, 10, HARD_PATH_BLESSING_CAP);
    assert_eq!(next, HARD_PATH_BLESSING_CAP);
    assert_eq!(applied, 2);

    let mult = compute_equation_synergy_bps_pure(u8::MAX, u8::MAX, u8::MAX);
    assert!((BASE_BPS..=MAX_REWARD_MULTIPLIER_BPS).contains(&mult));

    let rep_a = evaluate_equation_bounds(6, 3, 16);
    let rep_b = evaluate_equation_bounds(6, 3, 16);
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.active_tier, 3);

    let scaled =
        compute_extraction_scaling(MAX_SCALING_ASCENSION + 50, u16::MAX, u16::MAX, u64::MAX);
    assert!(scaled.reward_multiplier_bps <= MAX_REWARD_MULTIPLIER_BPS);
    assert!(scaled.hazard_multiplier_bps <= MAX_HAZARD_MULTIPLIER_BPS);
    assert_eq!(scaled.scaled_reward_shards, u64::MAX);

    let mut d1 = ReplayDigest::new(99);
    let mut d2 = ReplayDigest::new(99);
    d1.feed_str("alpha");
    d2.feed_str("alpha");
    assert_eq!(d1.to_hex(), d2.to_hex());
}

#[test]
fn failed_and_betrayed_extractions_preserve_starters_and_learned_designs() {
    let mut ledger = ExtractionCarryoverLedger::new(3)
        .with_learned_design(0)
        .with_learned_design(63)
        .with_learned_design(64); // Out-of-range slot is safely ignored.
    assert_eq!(ledger.learned_design_count(), 2);
    ledger.banked_materials = 250;
    ledger.banked_gem_shards = 120;
    ledger.pending_raid_materials = 75;

    let digest_before = ledger.digest_hex();
    let after_fail = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Failed, 999);
    assert_eq!(after_fail.starter_decks_count, 3);
    assert_eq!(after_fail.learned_design_mask, ledger.learned_design_mask);
    assert_eq!(after_fail.banked_materials, 250);
    assert_eq!(after_fail.banked_gem_shards, 120);
    assert_eq!(after_fail.pending_raid_materials, 0);
    assert_eq!(after_fail.forfeited_raid_materials, 75);
    assert_eq!(after_fail.failed_runs, 1);
    assert_ne!(after_fail.digest_hex(), digest_before);

    let after_betray = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Betrayed, 500);
    assert_eq!(after_betray.starter_decks_count, 3);
    assert_eq!(after_betray.learned_design_mask, ledger.learned_design_mask);
    assert_eq!(after_betray.pending_raid_materials, 0);
    assert_eq!(after_betray.forfeited_raid_materials, 75);

    let after_ok = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Extracted, 40);
    assert_eq!(after_ok.banked_materials, 325);
    assert_eq!(after_ok.banked_gem_shards, 160);
    assert_eq!(after_ok.forfeited_raid_materials, 0);
    assert_eq!(after_ok.extracted_runs, 1);
}
