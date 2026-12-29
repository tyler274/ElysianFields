#![forbid(unsafe_code)]
//! Audit QA tests for `ef-arena-onboarding-quests` starter-safety,
//! idempotent reward claiming, veteran 0 ms skip, and JSON tamper rejection.

use ef_arena_onboarding_quests::{
    ClaimOutcome, FRAME_NARRATOR_ID, OnboardingError, OnboardingProgress, OnboardingStatus,
    VoiceDistributionProfile, default_onboarding_catalog,
};

#[test]
fn veteran_skip_grants_all_starters_at_zero_ms_and_rewards_are_idempotent() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("trailblazer.audit");
    assert_eq!(progress.status, OnboardingStatus::NotStarted);

    let granted = progress.skip_tutorial(&catalog);
    assert_eq!(granted, 5);
    assert_eq!(progress.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(progress.skip_latency_ms, 0);
    assert!(progress.next_recommended_lesson(&catalog).is_none());
    assert!(progress.validate(&catalog).is_ok());

    // Tampered skip latency must fail validation.
    let mut bad_skip = progress.clone();
    bad_skip.skip_latency_ms = 250;
    assert_eq!(
        bad_skip.validate(&catalog),
        Err(OnboardingError::InvalidSkipLatency(250))
    );

    // Commercial voice fallback resolves to canonical frame narrator UUID.
    let voice_id = catalog.challenges[0]
        .mentor
        .intro_voice
        .resolved_voice_id(VoiceDistributionProfile::Commercial);
    assert_eq!(voice_id, FRAME_NARRATOR_ID);

    // Lesson completion and reward claiming are strictly idempotent.
    let mut guided = OnboardingProgress::new("trailblazer.guided");
    let first_lesson = &catalog.challenges[0].lessons[0];
    let first_out = guided
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("record 1");
    assert!(first_out.newly_completed);
    let repeat_out = guided
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("record 2");
    assert!(!repeat_out.newly_completed);

    let claim1 = guided
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("claim 1");
    assert!(matches!(claim1, ClaimOutcome::Claimed(_)));
    let claim2 = guided
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("claim 2");
    assert_eq!(claim2, ClaimOutcome::AlreadyClaimed);

    // Round-trip JSON is validated and deterministic.
    let json = guided.to_json().expect("serialize");
    let restored = OnboardingProgress::from_json(&json, &catalog).expect("restore");
    assert_eq!(restored.digest_hex(), guided.digest_hex());
}
