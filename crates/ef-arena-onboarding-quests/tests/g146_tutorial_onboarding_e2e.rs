#![forbid(unsafe_code)]
//! G146 5-WUBRG Color Challenge progression, duplicate-claim rejection, 0 ms
//! veteran skip, and Commercial narrator fallback E2E suite for
//! `ef-arena-onboarding-quests`.

use ef_arena_onboarding_quests::{
    ClaimOutcome, FRAME_NARRATOR_ID, OnboardingProgress, OnboardingStatus,
    default_onboarding_catalog, showcase_arena_onboarding,
};

#[test]
fn g146_color_challenge_is_idempotent_and_rejects_duplicate_reward_claims() {
    let catalog = default_onboarding_catalog();
    assert_eq!(catalog.challenges.len(), 5);

    let mut progress = OnboardingProgress::new("stelle.g146");
    let first_lesson = &catalog.challenges[0].lessons[0];

    let c1 = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("complete first lesson");
    assert!(c1.newly_completed);

    let c2 = progress
        .record_lesson_completion(&catalog, &first_lesson.lesson_id)
        .expect("repeat completion is idempotent");
    assert!(!c2.newly_completed);

    let r1 = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("first claim succeeds");
    assert!(matches!(r1, ClaimOutcome::Claimed(_)));
    let xp_after_first = progress.total_mastery_xp_claimed;

    let r2 = progress
        .claim_reward(&catalog, &first_lesson.reward_id)
        .expect("duplicate claim is idempotent");
    assert_eq!(r2, ClaimOutcome::AlreadyClaimed);
    assert_eq!(progress.total_mastery_xp_claimed, xp_after_first);
}

#[test]
fn g146_veteran_skip_is_zero_ms_preserves_starters_and_commercial_narrator() {
    let catalog = default_onboarding_catalog();
    let mut veteran = OnboardingProgress::new("veteran.g146");
    let starters = veteran.skip_tutorial(&catalog);
    assert_eq!(veteran.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(veteran.skip_latency_ms, 0);
    assert!(starters > 0);
    assert_eq!(veteran.granted_starter_decks.len(), starters);
    assert!(veteran.validate(&catalog).is_ok());

    let showcase = showcase_arena_onboarding();
    assert_eq!(showcase.challenge_count, 5);
    assert_eq!(showcase.veteran_skip_latency_ms, 0);
    assert_eq!(showcase.commercial_fallback_voice_id, FRAME_NARRATOR_ID);
}
