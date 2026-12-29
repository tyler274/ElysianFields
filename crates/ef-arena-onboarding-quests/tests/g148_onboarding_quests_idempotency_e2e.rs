//! Clean-room E2E tests for onboarding quest progression, idempotent reward claims,
//! veteran 0 ms skip safety, and deterministic JSON round-tripping.

#![forbid(unsafe_code)]

use ef_arena_onboarding_quests::{
    ClaimOutcome, FRAME_NARRATOR_ID, OnboardingError, OnboardingProgress, OnboardingStatus,
    VoiceDistributionProfile, default_onboarding_catalog,
};

#[test]
fn g148_onboarding_progression_claim_idempotency_and_roundtrip() {
    let catalog = default_onboarding_catalog();
    assert!(!catalog.challenges.is_empty());

    let mut progress = OnboardingProgress::new("trailblazer.g148");
    assert_eq!(progress.status, OnboardingStatus::NotStarted);
    assert!(progress.next_recommended_lesson(&catalog).is_some());

    let first_lesson = &catalog.challenges[0].lessons[0];
    let r1 = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("complete lesson");
    assert!(r1.newly_completed);
    let r2 = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("repeat lesson");
    assert!(!r2.newly_completed);

    // Reward claiming is strictly idempotent.
    let c1 = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("claim 1");
    let c2 = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("claim 2");
    assert!(matches!(c1, ClaimOutcome::Claimed(_)));
    assert_eq!(c2, ClaimOutcome::AlreadyClaimed);

    // Commercial voice routing falls back to the locked frame narrator UUID.
    let resolved = catalog.challenges[0]
        .mentor
        .intro_voice
        .resolved_voice_id(VoiceDistributionProfile::Commercial);
    assert_eq!(resolved, FRAME_NARRATOR_ID);

    // Deterministic validated JSON round-trip.
    let json = progress.to_json().expect("serialize");
    let restored = OnboardingProgress::from_json(&json, &catalog).expect("deserialize");
    assert_eq!(restored.digest_hex(), progress.digest_hex());
    assert!(json.is_ascii());
}

#[test]
fn g148_onboarding_veteran_skip_is_zero_ms_and_rejects_tamper() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("veteran.g148");
    let granted = progress.skip_tutorial(&catalog);
    assert_eq!(granted, catalog.challenges.len());
    assert_eq!(progress.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(progress.skip_latency_ms, 0);
    assert!(progress.validate(&catalog).is_ok());

    let mut tampered = progress.clone();
    tampered.skip_latency_ms = 500;
    assert_eq!(
        tampered.validate(&catalog),
        Err(OnboardingError::InvalidSkipLatency(500))
    );
}
