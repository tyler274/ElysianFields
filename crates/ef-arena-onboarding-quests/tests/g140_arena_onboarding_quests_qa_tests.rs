//! Integration QA tests for `ef-arena-onboarding-quests` covering full
//! five-color progression, unlock gates, idempotent reward claims, veteran
//! 0 ms skip, tamper validation, and commercial voice fallback contracts.

#![forbid(unsafe_code)]

use ef_arena_onboarding_quests::{
    ALL_FEATURE_QUESTS_MASK, ClaimOutcome, CommanderFeatureQuestLedger, FEATURE_QUEST_COUNT,
    FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, FeatureClaimOutcome, FeatureQuestId,
    FeatureQuestLedgerMask, OnboardingError, OnboardingProgress, OnboardingStatus,
    VoiceDistributionProfile, default_onboarding_catalog, showcase_arena_onboarding,
};

#[test]
fn full_five_color_progression_unlock_gates_and_idempotent_rewards() {
    let catalog = default_onboarding_catalog();
    assert_eq!(catalog.challenges.len(), 5);
    assert_eq!(catalog.lesson_count(), 20);
    assert_eq!(catalog.finale_count(), 5);

    let mut progress = OnboardingProgress::new("qa.full");
    assert_eq!(progress.status, OnboardingStatus::NotStarted);
    assert_eq!(progress.completion_bps(&catalog), 0);
    assert!(progress.next_recommended_lesson(&catalog).is_some());

    let first_reward = &catalog.challenges[0].challenge_reward_id;
    assert_eq!(
        progress.claim_reward(&catalog, first_reward),
        Err(OnboardingError::RewardNotEarned(first_reward.clone()))
    );

    let mut expected_xp = 0u32;
    let mut expected_common = 0u32;
    let mut expected_uncommon = 0u32;
    let mut expected_rare = 0u32;
    let mut expected_mythic = 0u32;

    for challenge in &catalog.challenges {
        for lesson in &challenge.lessons {
            let first = progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .expect("record lesson");
            assert!(first.newly_completed);

            let repeat = progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .expect("repeat lesson");
            assert!(!repeat.newly_completed);

            match progress
                .claim_reward(&catalog, &lesson.reward_id)
                .expect("claim lesson reward")
            {
                ClaimOutcome::Claimed(r) => {
                    expected_xp += r.mastery_xp;
                    expected_common += r.wildcard_common;
                    expected_uncommon += r.wildcard_uncommon;
                    expected_rare += r.wildcard_rare;
                    expected_mythic += r.wildcard_mythic;
                }
                ClaimOutcome::AlreadyClaimed => panic!("first claim must succeed"),
            }
            assert_eq!(
                progress.claim_reward(&catalog, &lesson.reward_id),
                Ok(ClaimOutcome::AlreadyClaimed)
            );
        }

        match progress
            .claim_reward(&catalog, &challenge.challenge_reward_id)
            .expect("claim challenge reward")
        {
            ClaimOutcome::Claimed(r) => {
                expected_xp += r.mastery_xp;
                expected_common += r.wildcard_common;
                expected_uncommon += r.wildcard_uncommon;
                expected_rare += r.wildcard_rare;
                expected_mythic += r.wildcard_mythic;
            }
            ClaimOutcome::AlreadyClaimed => panic!("first challenge claim must succeed"),
        }
        assert_eq!(
            progress.claim_reward(&catalog, &challenge.challenge_reward_id),
            Ok(ClaimOutcome::AlreadyClaimed)
        );
        assert!(
            progress
                .granted_starter_decks
                .contains(&challenge.starter_deck_id)
        );
    }

    assert_eq!(progress.status, OnboardingStatus::Completed);
    assert_eq!(progress.completion_bps(&catalog), 10_000);
    assert!(progress.next_recommended_lesson(&catalog).is_none());
    assert_eq!(progress.granted_starter_decks.len(), 5);
    assert_eq!(progress.total_mastery_xp_claimed, expected_xp);
    assert_eq!(progress.total_wildcards_common, expected_common);
    assert_eq!(progress.total_wildcards_uncommon, expected_uncommon);
    assert_eq!(progress.total_wildcards_rare, expected_rare);
    assert_eq!(progress.total_wildcards_mythic, expected_mythic);
    for gate in &catalog.unlock_gates {
        assert!(progress.is_mode_unlocked(&catalog, gate.mode));
    }

    progress.validate(&catalog).expect("valid completed state");
    let json = progress.to_json().expect("serialize progress");
    let decoded = OnboardingProgress::from_json(&json, &catalog).expect("deserialize progress");
    assert_eq!(decoded.fnv1a64_digest(), progress.fnv1a64_digest());
    assert_eq!(decoded.digest_hex(), progress.digest_hex());
}

#[test]
fn veteran_skip_zero_ms_unlock_and_tamper_validation_fail_closed() {
    let catalog = default_onboarding_catalog();
    let mut veteran = OnboardingProgress::new("qa.veteran");
    let granted = veteran.skip_tutorial(&catalog);
    assert_eq!(granted, 5);
    assert_eq!(veteran.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(veteran.skip_latency_ms, 0);
    assert!(veteran.next_recommended_lesson(&catalog).is_none());
    for gate in &catalog.unlock_gates {
        if gate.allow_veteran_skip {
            assert!(veteran.is_mode_unlocked(&catalog, gate.mode));
        }
    }
    assert!(veteran.validate(&catalog).is_ok());

    assert_eq!(
        veteran.record_lesson_completion(&catalog, "no.such.lesson"),
        Err(OnboardingError::UnknownLesson("no.such.lesson".to_owned()))
    );
    assert_eq!(
        veteran.claim_reward(&catalog, "no.such.reward"),
        Err(OnboardingError::UnknownReward("no.such.reward".to_owned()))
    );

    let mut bad_schema = veteran.clone();
    bad_schema.schema_version = catalog.schema_version + 1;
    assert_eq!(
        bad_schema.validate(&catalog),
        Err(OnboardingError::UnsupportedSchemaVersion(
            catalog.schema_version + 1
        ))
    );

    let mut bad_latency = veteran.clone();
    bad_latency.skip_latency_ms = 5;
    assert_eq!(
        bad_latency.validate(&catalog),
        Err(OnboardingError::InvalidSkipLatency(5))
    );

    let mut bad_lesson = veteran.clone();
    bad_lesson
        .completed_lessons
        .insert("bogus.lesson".to_owned());
    assert_eq!(
        bad_lesson.validate(&catalog),
        Err(OnboardingError::UnknownLesson("bogus.lesson".to_owned()))
    );

    let mut bad_deck = veteran;
    bad_deck
        .granted_starter_decks
        .insert("bogus.deck".to_owned());
    assert_eq!(
        bad_deck.validate(&catalog),
        Err(OnboardingError::UnknownStarterDeck("bogus.deck".to_owned()))
    );
}

#[test]
fn commercial_voice_fallback_and_showcase_determinism() {
    let catalog = default_onboarding_catalog();
    for challenge in &catalog.challenges {
        if challenge.mentor.intro_voice.non_commercial_only {
            assert_eq!(
                challenge
                    .mentor
                    .intro_voice
                    .resolved_voice_id(VoiceDistributionProfile::Commercial),
                FRAME_NARRATOR_ID
            );
            assert_eq!(
                challenge
                    .mentor
                    .intro_voice
                    .resolved_voice_name(VoiceDistributionProfile::Commercial),
                FRAME_NARRATOR_NAME
            );
        }
        for lesson in &challenge.lessons {
            if lesson.narrator_cue.non_commercial_only {
                assert_eq!(
                    lesson
                        .narrator_cue
                        .resolved_voice_id(VoiceDistributionProfile::Commercial),
                    FRAME_NARRATOR_ID
                );
            }
        }
    }

    let a = showcase_arena_onboarding();
    let b = showcase_arena_onboarding();
    assert_eq!(a, b);
    assert_eq!(a.challenge_count, 5);
    assert_eq!(a.lesson_count, 20);
    assert_eq!(a.finale_count, 5);
    assert_eq!(a.veteran_skip_latency_ms, 0);
    assert_eq!(a.commercial_fallback_voice_id, FRAME_NARRATOR_ID);

    let mask = FeatureQuestLedgerMask::from_raw(0b0011, 0b1111);
    assert_eq!(mask.claimed_mask, 0b0011);

    let mut ledger = CommanderFeatureQuestLedger::new("qa.ledger");
    for quest in FeatureQuestId::ALL {
        assert!(ledger.record_completion(quest));
        assert!(matches!(
            ledger.claim_quest_reward(quest),
            FeatureClaimOutcome::Claimed { .. }
        ));
        assert_eq!(
            ledger.claim_quest_reward(quest),
            FeatureClaimOutcome::AlreadyClaimed { quest_id: quest }
        );
    }
    assert_eq!(ledger.mask_state.completed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger.mask_state.claimed_mask, ALL_FEATURE_QUESTS_MASK);
    assert_eq!(ledger.permanent_design_count(), FEATURE_QUEST_COUNT);
}
