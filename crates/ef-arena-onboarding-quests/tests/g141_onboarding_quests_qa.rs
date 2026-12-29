#![forbid(unsafe_code)]
//! Wave G141.45 QA suite for `ef-arena-onboarding-quests`.
//!
//! Covers:
//! - 4-quest Commander feature quest ledger completion monotonicity and idempotent claims
//! - Strictly non-pay-to-win invariants and Commercial narrator fallback UUID
//! - 5-color onboarding showcase determinism, veteran 0 ms skip, and save JSON round-trip
//! - Mask clamping (`from_raw`) preventing claimed-without-completed states

use ef_arena_onboarding_quests::{
    ALL_FEATURE_QUESTS_MASK, CommanderFeatureQuestLedger, FEATURE_QUEST_COUNT, FRAME_NARRATOR_ID,
    FeatureClaimOutcome, FeatureClaimResult, FeatureQuestId, FeatureQuestLedgerMask,
    default_feature_quest_specs, default_onboarding_catalog, showcase_arena_onboarding,
};

#[test]
fn feature_quest_ledger_is_monotonic_idempotent_and_non_pay_to_win() {
    let specs = default_feature_quest_specs();
    assert_eq!(specs.len(), FEATURE_QUEST_COUNT);
    for spec in specs {
        assert!(spec.preserves_starter_decks);
        assert_eq!(spec.pay_to_win_stat_bonus, 0);
        assert_eq!(spec.commercial_narrator_voice_id, FRAME_NARRATOR_ID);
    }

    // Raw mask constructor clamps claimed bits to completed bits.
    let clamped = FeatureQuestLedgerMask::from_raw(0b0001, 0b1111);
    assert_eq!(clamped.completed_mask, 0b0001);
    assert_eq!(clamped.claimed_mask, 0b0001);
    assert_eq!(clamped.permanent_design_count, 1);

    let (still_unclaimed, not_done) = clamped.claim_reward(FeatureQuestId::Rule0DecklistPrivacy);
    assert_eq!(not_done, FeatureClaimResult::NotCompleted);
    assert_eq!(still_unclaimed, clamped);

    let mut ledger_a = CommanderFeatureQuestLedger::new("tb.alpha");
    let mut ledger_b = CommanderFeatureQuestLedger::new("tb.alpha");
    assert!(ledger_a.is_non_pay_to_win());
    assert!(ledger_a.starter_decks_intact);

    // Claiming before completion fails cleanly without granting rewards.
    for quest in FeatureQuestId::ALL {
        assert_eq!(
            ledger_a.claim_quest_reward(quest),
            FeatureClaimOutcome::NotCompleted { quest_id: quest }
        );
    }
    assert_eq!(ledger_a.permanent_design_count(), 0);

    // Completing and claiming every quest grants rewards strictly once.
    for quest in FeatureQuestId::ALL {
        assert!(ledger_a.record_completion(quest));
        assert!(!ledger_a.record_completion(quest));
        assert!(ledger_b.record_completion(quest));

        let first_a = ledger_a.claim_quest_reward(quest);
        let first_b = ledger_b.claim_quest_reward(quest);
        assert!(matches!(first_a, FeatureClaimOutcome::Claimed { .. }));
        assert_eq!(first_a, first_b);

        assert_eq!(
            ledger_a.claim_quest_reward(quest),
            FeatureClaimOutcome::AlreadyClaimed { quest_id: quest }
        );
    }

    assert_eq!(ledger_a.mask_state.completed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger_a.mask_state.claimed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger_a.permanent_design_count(), FEATURE_QUEST_COUNT);
    assert!(ledger_a.starter_decks_intact);
    assert!(ledger_a.is_non_pay_to_win());
    assert_eq!(ledger_a.digest_hex(), ledger_b.digest_hex());
}

#[test]
fn arena_onboarding_showcase_is_deterministic_with_commercial_narrator_fallback() {
    let catalog = default_onboarding_catalog();
    assert_eq!(catalog.challenges.len(), 5);

    let run_a = showcase_arena_onboarding();
    let run_b = showcase_arena_onboarding();
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.veteran_skip_latency_ms, 0);
    assert_eq!(run_a.commercial_fallback_voice_id, FRAME_NARRATOR_ID);
    assert_eq!(FRAME_NARRATOR_ID, "00613a3b-6460-4b4c-81df-13b06418310e");

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
    let roundtrip: ef_arena_onboarding_quests::OnboardingShowcase =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(roundtrip, run_a);
}
