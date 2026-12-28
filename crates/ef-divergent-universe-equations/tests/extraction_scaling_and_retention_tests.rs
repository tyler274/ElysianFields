#![forbid(unsafe_code)]
//! Integration tests for bounded Divergent Universe extraction scaling,
//! failed-extraction isolation, and permanent learned-design retention.

use ef_divergent_universe_equations::{
    BASE_BPS, EXTRACTION_SAFETY_KANI_HARNESS_COUNT, ExtractionCarryoverLedger,
    ExtractionOutcomeKind, MAX_HAZARD_MULTIPLIER_BPS, MAX_REWARD_MULTIPLIER_BPS,
    compute_extraction_scaling, settle_extraction_outcome,
};

#[test]
fn extraction_scaling_stays_bounded_under_extreme_ascension_and_stacks() {
    assert_eq!(EXTRACTION_SAFETY_KANI_HARNESS_COUNT, 2);
    let base = compute_extraction_scaling(0, 0, 0, 100);
    assert_eq!(base.reward_multiplier_bps, BASE_BPS);
    assert_eq!(base.hazard_multiplier_bps, BASE_BPS);
    assert_eq!(base.scaled_reward_shards, 100);

    let extreme = compute_extraction_scaling(255, u16::MAX, u16::MAX, 1_000);
    assert_eq!(extreme.reward_multiplier_bps, MAX_REWARD_MULTIPLIER_BPS);
    assert_eq!(extreme.hazard_multiplier_bps, MAX_HAZARD_MULTIPLIER_BPS);
    assert_eq!(extreme.scaled_reward_shards, 5_000);

    let huge_base = compute_extraction_scaling(20, 12, 20, u64::MAX);
    assert_eq!(huge_base.reward_multiplier_bps, MAX_REWARD_MULTIPLIER_BPS);
    assert_eq!(huge_base.scaled_reward_shards, u64::MAX);
}

#[test]
fn failed_and_betrayed_extractions_never_lose_starters_banked_stash_or_designs() {
    let mut ledger = ExtractionCarryoverLedger::new(5)
        .with_learned_design(1)
        .with_learned_design(7)
        .with_learned_design(33);
    ledger.pending_raid_materials = 40;
    assert_eq!(ledger.learned_design_count(), 3);

    // First run extracts cleanly -> banks materials and shards.
    let extracted = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Extracted, 250);
    assert_eq!(extracted.banked_materials, 40);
    assert_eq!(extracted.banked_gem_shards, 250);
    assert_eq!(extracted.pending_raid_materials, 0);
    assert_eq!(extracted.extracted_runs, 1);

    // Second run fails with new pending loot -> only pending loot forfeits.
    let mut next_run = extracted;
    next_run.pending_raid_materials = 18;
    let failed = settle_extraction_outcome(next_run, ExtractionOutcomeKind::Failed, 999);
    assert_eq!(failed.starter_decks_count, 5);
    assert_eq!(failed.learned_design_count(), 3);
    assert_eq!(failed.banked_materials, 40);
    assert_eq!(failed.banked_gem_shards, 250);
    assert_eq!(failed.pending_raid_materials, 0);
    assert_eq!(failed.forfeited_raid_materials, 18);
    assert_eq!(failed.failed_runs, 1);

    // Third run betrayed -> starters, banked stash, and learned designs untouched.
    let mut third_run = failed;
    third_run.pending_raid_materials = 9;
    let betrayed = settle_extraction_outcome(third_run, ExtractionOutcomeKind::Betrayed, 500);
    assert_eq!(betrayed.starter_decks_count, 5);
    assert_eq!(betrayed.learned_design_count(), 3);
    assert_eq!(betrayed.banked_materials, 40);
    assert_eq!(betrayed.banked_gem_shards, 250);
    assert_eq!(betrayed.forfeited_raid_materials, 27);
    assert_eq!(betrayed.failed_runs, 2);

    // Deterministic FNV-1a digest.
    let d1 = betrayed.digest_hex();
    let d2 = betrayed.digest_hex();
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);
}
