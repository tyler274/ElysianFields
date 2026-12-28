//! G146.54 E2E QA suite for `ef-divergent-universe-equations`:
//! - Equation tier, blessing cap, and extraction scaling bounds under `u8::MAX`/`u64::MAX`
//! - Starter-deck and learned-design conservation across failed extractions

#![forbid(unsafe_code)]

use ef_divergent_universe_equations::{
    BASE_BPS, ExtractionCarryoverLedger, ExtractionOutcomeKind, HARD_PATH_BLESSING_CAP,
    MAX_HAZARD_MULTIPLIER_BPS, MAX_REWARD_MULTIPLIER_BPS, MAX_SCALING_ASCENSION,
    clamp_blessing_count_pure, compute_equation_synergy_bps_pure, compute_extraction_scaling,
    settle_extraction_outcome,
};

#[test]
fn divergent_equations_conserve_starters_and_clamp_multipliers() {
    assert_eq!(
        clamp_blessing_count_pure(u8::MAX, u8::MAX),
        HARD_PATH_BLESSING_CAP
    );
    let syn = compute_equation_synergy_bps_pure(u8::MAX, u8::MAX, u8::MAX);
    assert!((BASE_BPS..=MAX_REWARD_MULTIPLIER_BPS).contains(&syn));

    let scaled =
        compute_extraction_scaling(MAX_SCALING_ASCENSION + 100, u16::MAX, u16::MAX, u64::MAX);
    assert!(scaled.reward_multiplier_bps <= MAX_REWARD_MULTIPLIER_BPS);
    assert!(scaled.hazard_multiplier_bps <= MAX_HAZARD_MULTIPLIER_BPS);
    assert_eq!(scaled.scaled_reward_shards, u64::MAX);

    let mut ledger = ExtractionCarryoverLedger::new(3)
        .with_learned_design(0)
        .with_learned_design(63)
        .with_learned_design(99);
    ledger.banked_materials = 100;
    let settled = settle_extraction_outcome(ledger, ExtractionOutcomeKind::Failed, 7);
    assert_eq!(settled.starter_decks_count, 3);
    assert_eq!(settled.learned_design_mask, ledger.learned_design_mask);
    assert_eq!(settled.banked_materials, 100);
}
