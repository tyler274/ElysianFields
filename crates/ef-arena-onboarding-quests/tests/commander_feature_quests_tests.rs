//! Integration tests for Commander feature onboarding quests, permanent non-pay-to-win
//! learned gem-design rewards, idempotent claiming, and deterministic FNV-1a digests.

use ef_arena_onboarding_quests::{
    ALL_FEATURE_QUESTS_MASK, CommanderFeatureQuestLedger, FEATURE_QUEST_COUNT, FRAME_NARRATOR_ID,
    FeatureClaimOutcome, FeatureClaimResult, FeatureQuestId, FeatureQuestLedgerMask,
    default_feature_quest_specs,
};

#[test]
fn specs_cover_four_features_non_pay_to_win_and_preserve_starters() {
    let specs = default_feature_quest_specs();
    assert_eq!(specs.len(), FEATURE_QUEST_COUNT);
    for spec in specs {
        assert!(spec.preserves_starter_decks);
        assert_eq!(spec.pay_to_win_stat_bonus, 0);
        assert_eq!(spec.commercial_narrator_voice_id, FRAME_NARRATOR_ID);
        assert!(spec.slug.starts_with("commander."));
        assert!(spec.permanent_gem_design_id.starts_with("design."));
    }
}

#[test]
fn completion_is_monotonic_and_rewards_claim_idempotently() {
    let mut ledger = CommanderFeatureQuestLedger::new("seat-0-player");
    assert!(ledger.is_non_pay_to_win());
    assert!(ledger.starter_decks_intact);
    assert_eq!(ledger.mask_state.completed_count(), 0);

    // Claiming before completion does nothing.
    assert_eq!(
        ledger.claim_quest_reward(FeatureQuestId::SmartAutoPassAndStackHold),
        FeatureClaimOutcome::NotCompleted {
            quest_id: FeatureQuestId::SmartAutoPassAndStackHold
        }
    );

    let mut prev_completed = 0u8;
    for quest in FeatureQuestId::ALL {
        assert!(ledger.record_completion(quest));
        assert!(!ledger.record_completion(quest));
        let curr = ledger.mask_state.completed_count();
        assert!(curr > prev_completed);
        prev_completed = curr;

        let spec = quest.spec();
        let first = ledger.claim_quest_reward(quest);
        assert_eq!(
            first,
            FeatureClaimOutcome::Claimed {
                quest_id: quest,
                permanent_gem_design_id: spec.permanent_gem_design_id.to_owned(),
                mastery_xp: spec.mastery_xp_reward,
                raw_gem_shards: spec.raw_gem_shards_reward,
            }
        );
        let xp_after_first = ledger.mask_state.total_xp_awarded;
        let shards_after_first = ledger.mask_state.total_raw_shards_awarded;
        let designs_after_first = ledger.permanent_design_count();

        // Second claim is strictly idempotent.
        assert_eq!(
            ledger.claim_quest_reward(quest),
            FeatureClaimOutcome::AlreadyClaimed { quest_id: quest }
        );
        assert_eq!(ledger.mask_state.total_xp_awarded, xp_after_first);
        assert_eq!(
            ledger.mask_state.total_raw_shards_awarded,
            shards_after_first
        );
        assert_eq!(ledger.permanent_design_count(), designs_after_first);
    }

    assert_eq!(ledger.mask_state.completed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger.mask_state.claimed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger.mask_state.total_xp_awarded, 700);
    assert_eq!(ledger.mask_state.total_raw_shards_awarded, 10);
    assert_eq!(ledger.permanent_design_count(), FEATURE_QUEST_COUNT);
    assert!(ledger.is_non_pay_to_win());
}

#[test]
fn mask_and_ledger_digest_roundtrip_deterministically() {
    let raw = FeatureQuestLedgerMask::from_raw(0b0101, 0b1111);
    assert_eq!(raw.completed_mask, 0b0101);
    assert_eq!(raw.claimed_mask, 0b0101);
    let (again, res) = raw.claim_reward(FeatureQuestId::AnteStarterSafetyAndRaid);
    assert_eq!(res, FeatureClaimResult::AlreadyClaimed);
    assert_eq!(again, raw);

    let mut l1 = CommanderFeatureQuestLedger::new("trailblazer");
    let _ = l1.record_completion(FeatureQuestId::LapidaryGemAndIntaglio);
    let _ = l1.claim_quest_reward(FeatureQuestId::LapidaryGemAndIntaglio);

    let encoded = serde_json::to_string(&l1).expect("serialize ledger");
    let l2: CommanderFeatureQuestLedger =
        serde_json::from_str(&encoded).expect("deserialize ledger");
    assert_eq!(l1, l2);
    assert_eq!(l1.digest_fnv1a(), l2.digest_fnv1a());
    assert_eq!(l1.digest_hex(), l2.digest_hex());
    assert_eq!(l1.digest_hex().len(), 16);

    let l3 = CommanderFeatureQuestLedger::new("trailblazer");
    assert_ne!(l1.digest_fnv1a(), l3.digest_fnv1a());
}
