#![forbid(unsafe_code)]

use ef_arena_onboarding_quests::{
    ClaimOutcome, FRAME_NARRATOR_ID, FeatureQuestId, OnboardingError, OnboardingProgress,
    OnboardingStatus, default_feature_quest_specs, default_onboarding_catalog,
    showcase_arena_onboarding,
};

#[test]
fn onboarding_reward_claims_are_idempotent_and_block_unearned_or_unknown() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("g143-onboarding");

    assert_eq!(
        progress.record_lesson_completion(&catalog, "lesson.missing"),
        Err(OnboardingError::UnknownLesson("lesson.missing".to_owned()))
    );
    assert_eq!(
        progress.claim_reward(&catalog, "reward.missing"),
        Err(OnboardingError::UnknownReward("reward.missing".to_owned()))
    );

    let first_challenge = &catalog.challenges[0];
    let first_lesson = &first_challenge.lessons[0];
    assert_eq!(
        progress.claim_reward(&catalog, &first_lesson.reward_id),
        Err(OnboardingError::RewardNotEarned(
            first_lesson.reward_id.clone()
        ))
    );

    let outcome = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("record lesson");
    assert!(outcome.newly_completed);
    let repeat = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("repeat lesson");
    assert!(!repeat.newly_completed);

    let first_claim = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("first claim");
    assert!(matches!(first_claim, ClaimOutcome::Claimed(_)));
    let second_claim = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("repeat claim");
    assert_eq!(second_claim, ClaimOutcome::AlreadyClaimed);
}

#[test]
fn feature_quest_specs_are_non_p2w_ascii_and_showcase_matches_veteran_skip() {
    let specs = default_feature_quest_specs();
    assert_eq!(specs.len(), FeatureQuestId::ALL.len());
    for spec in &specs {
        assert!(spec.slug.is_ascii());
        assert!(spec.title.is_ascii());
        assert!(spec.objective.is_ascii());
        assert!(spec.preserves_starter_decks);
        assert_eq!(spec.pay_to_win_stat_bonus, 0);
        assert_eq!(spec.commercial_narrator_voice_id, FRAME_NARRATOR_ID);
    }

    let catalog = default_onboarding_catalog();
    let mut vet = OnboardingProgress::new("g143-vet");
    let granted = vet.skip_tutorial(&catalog);
    assert_eq!(vet.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(vet.skip_latency_ms, 0);
    assert_eq!(granted, catalog.challenges.len());

    let s1 = showcase_arena_onboarding();
    let s2 = showcase_arena_onboarding();
    assert_eq!(s1, s2);
    assert_eq!(s1.commercial_fallback_voice_id, FRAME_NARRATOR_ID);
    assert!(serde_json::to_string(&s1).expect("json").is_ascii());
}
