//! Targeted QA regression tests for onboarding quest reward conservation,
//! progression bounds, duplicate completion rejection, and deterministic digests.
#![forbid(unsafe_code)]

use ef_arena_onboarding_quests::{
    ClaimOutcome, CommanderFeatureQuestLedger, FEATURE_QUEST_COUNT, FRAME_NARRATOR_ID,
    FeatureClaimOutcome, FeatureClaimResult, FeatureQuestId, FeatureQuestLedgerMask,
    OnboardingError, OnboardingProgress, OnboardingStatus, default_feature_quest_specs,
    default_onboarding_catalog, showcase_arena_onboarding,
};

#[test]
fn onboarding_reward_conservation_idempotency_and_tamper_rejection() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("trailblazer.g142");
    assert_eq!(progress.status, OnboardingStatus::NotStarted);
    assert_eq!(progress.completion_bps(&catalog), 0);

    // Unknown lesson/reward fail closed.
    assert!(matches!(
        progress.record_lesson_completion(&catalog, "lesson.nonexistent"),
        Err(OnboardingError::UnknownLesson(_))
    ));
    assert!(matches!(
        progress.claim_reward(&catalog, "reward.nonexistent"),
        Err(OnboardingError::UnknownReward(_))
    ));

    // Claiming an unearned valid reward fails closed without mutating totals.
    let first_challenge = &catalog.challenges[0];
    let first_lesson = &first_challenge.lessons[0];
    assert!(matches!(
        progress.claim_reward(&catalog, &first_lesson.reward_id),
        Err(OnboardingError::RewardNotEarned(_))
    ));
    assert_eq!(progress.total_mastery_xp_claimed, 0);

    // Complete all lessons in order; duplicate completions return newly_completed == false.
    let mut expected_xp = 0u32;
    let mut expected_c = 0u32;
    let mut expected_u = 0u32;
    let mut expected_r = 0u32;
    let mut expected_m = 0u32;

    for challenge in &catalog.challenges {
        for lesson in &challenge.lessons {
            let first = progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .expect("complete lesson");
            assert!(first.newly_completed);
            let dup = progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .expect("duplicate completion is idempotent");
            assert!(!dup.newly_completed);

            match progress
                .claim_reward(&catalog, &lesson.reward_id)
                .expect("claim earned lesson reward")
            {
                ClaimOutcome::Claimed(r) => {
                    expected_xp = expected_xp.saturating_add(r.mastery_xp);
                    expected_c = expected_c.saturating_add(r.wildcard_common);
                    expected_u = expected_u.saturating_add(r.wildcard_uncommon);
                    expected_r = expected_r.saturating_add(r.wildcard_rare);
                    expected_m = expected_m.saturating_add(r.wildcard_mythic);
                }
                ClaimOutcome::AlreadyClaimed => panic!("first claim must succeed"),
            }
            assert_eq!(
                progress
                    .claim_reward(&catalog, &lesson.reward_id)
                    .expect("repeat claim"),
                ClaimOutcome::AlreadyClaimed
            );
        }

        match progress
            .claim_reward(&catalog, &challenge.challenge_reward_id)
            .expect("claim challenge reward")
        {
            ClaimOutcome::Claimed(r) => {
                expected_xp = expected_xp.saturating_add(r.mastery_xp);
                expected_c = expected_c.saturating_add(r.wildcard_common);
                expected_u = expected_u.saturating_add(r.wildcard_uncommon);
                expected_r = expected_r.saturating_add(r.wildcard_rare);
                expected_m = expected_m.saturating_add(r.wildcard_mythic);
            }
            ClaimOutcome::AlreadyClaimed => panic!("first challenge claim must succeed"),
        }
        assert_eq!(
            progress
                .claim_reward(&catalog, &challenge.challenge_reward_id)
                .expect("repeat challenge claim"),
            ClaimOutcome::AlreadyClaimed
        );
    }

    assert_eq!(progress.status, OnboardingStatus::Completed);
    assert_eq!(progress.completion_bps(&catalog), 10_000);
    assert_eq!(progress.total_mastery_xp_claimed, expected_xp);
    assert_eq!(progress.total_wildcards_common, expected_c);
    assert_eq!(progress.total_wildcards_uncommon, expected_u);
    assert_eq!(progress.total_wildcards_rare, expected_r);
    assert_eq!(progress.total_wildcards_mythic, expected_m);

    // JSON round-trip preserves exact state and deterministic digest.
    let json = progress.to_json().expect("serialize");
    let restored = OnboardingProgress::from_json(&json, &catalog).expect("restore");
    assert_eq!(restored.digest_hex(), progress.digest_hex());

    // Tampered schema version and unearned reward claim fail closed on validate().
    let mut bad_schema = progress.clone();
    bad_schema.schema_version = 999;
    assert!(matches!(
        bad_schema.validate(&catalog),
        Err(OnboardingError::UnsupportedSchemaVersion(999))
    ));

    let mut bad_skip = OnboardingProgress::new("veteran.bad");
    bad_skip.skip_tutorial(&catalog);
    bad_skip.skip_latency_ms = 5;
    assert!(matches!(
        bad_skip.validate(&catalog),
        Err(OnboardingError::InvalidSkipLatency(5))
    ));
}

#[test]
fn commander_feature_quests_enforce_non_p2w_idempotent_claims_and_determinism() {
    let specs = default_feature_quest_specs();
    assert_eq!(specs.len(), FEATURE_QUEST_COUNT);
    for spec in &specs {
        assert_eq!(spec.pay_to_win_stat_bonus, 0);
        assert!(spec.preserves_starter_decks);
        assert_eq!(spec.commercial_narrator_voice_id, FRAME_NARRATOR_ID);
    }

    let mut ledger = CommanderFeatureQuestLedger::new("trailblazer.features");
    assert!(ledger.is_non_pay_to_win());
    let empty_digest = ledger.digest_hex();

    // Claim before completion fails closed.
    let first_q = FeatureQuestId::SmartAutoPassAndStackHold;
    assert_eq!(
        ledger.claim_quest_reward(first_q),
        FeatureClaimOutcome::NotCompleted { quest_id: first_q }
    );

    // Duplicate completion is rejected cleanly (returns false).
    assert!(ledger.record_completion(first_q));
    assert!(!ledger.record_completion(first_q));

    // Bitmask construction masks forged claimed bits down to completed bits.
    let sanitized_mask = FeatureQuestLedgerMask::from_raw(0b0001, 0b1111);
    assert_eq!(sanitized_mask.completed_count(), 1);
    assert_eq!(sanitized_mask.claimed_count(), 1);
    let (_, claim_status) = sanitized_mask.claim_reward(first_q);
    assert_eq!(claim_status, FeatureClaimResult::AlreadyClaimed);

    let mut total_xp = 0u32;
    let mut total_shards = 0u32;
    for quest in FeatureQuestId::ALL {
        let _ = ledger.record_completion(quest);
        match ledger.claim_quest_reward(quest) {
            FeatureClaimOutcome::Claimed {
                mastery_xp,
                raw_gem_shards,
                ..
            } => {
                total_xp = total_xp.saturating_add(mastery_xp);
                total_shards = total_shards.saturating_add(raw_gem_shards);
            }
            other => panic!("expected first claim for {quest:?}, got {other:?}"),
        }
        assert_eq!(
            ledger.claim_quest_reward(quest),
            FeatureClaimOutcome::AlreadyClaimed { quest_id: quest }
        );
    }
    assert_eq!(ledger.permanent_design_count(), FEATURE_QUEST_COUNT);
    assert_eq!(ledger.mask_state.total_xp_awarded, total_xp);
    assert_eq!(ledger.mask_state.total_raw_shards_awarded, total_shards);
    assert_ne!(ledger.digest_hex(), empty_digest);

    // Showcase is deterministic across calls and uses commercial Aha fallback UUID.
    let a = showcase_arena_onboarding();
    let b = showcase_arena_onboarding();
    assert_eq!(a, b);
    assert_eq!(a.commercial_fallback_voice_id, FRAME_NARRATOR_ID);
    assert_eq!(a.veteran_skip_latency_ms, 0);
}
