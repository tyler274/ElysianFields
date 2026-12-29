#![forbid(unsafe_code)]

use ef_arena_onboarding_quests::{
    FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, OnboardingError, OnboardingProgress,
    default_onboarding_catalog,
};

#[test]
fn validate_rejects_unearned_claimed_reward_and_incomplete_challenge() {
    let catalog = default_onboarding_catalog();

    let mut forged_reward = OnboardingProgress::new("audit.forged_reward");
    let valid_reward_id = catalog.challenges[0].lessons[0].reward_id.clone();
    forged_reward
        .claimed_rewards
        .insert(valid_reward_id.clone());
    assert_eq!(
        forged_reward.validate(&catalog),
        Err(OnboardingError::RewardNotEarned(valid_reward_id))
    );

    let mut forged_challenge = OnboardingProgress::new("audit.forged_challenge");
    forged_challenge
        .completed_challenges
        .insert("ch.w".to_owned());
    assert_eq!(
        forged_challenge.validate(&catalog),
        Err(OnboardingError::CounterMismatch {
            field: "completed_challenges",
            actual: 0,
            expected: 5,
        })
    );

    let json = forged_reward.to_json().expect("serialize forged");
    assert!(OnboardingProgress::from_json(&json, &catalog).is_err());
}

#[test]
fn replaying_last_lesson_does_not_reemit_challenge_completed() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("audit.replay");
    let white = catalog.find_challenge("ch.w").expect("white challenge");

    let mut completions = Vec::new();
    for lesson in &white.lessons {
        completions.push(
            progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .expect("record lesson"),
        );
    }
    assert!(
        completions
            .last()
            .expect("last outcome")
            .challenge_completed
    );

    let replay = progress
        .record_lesson_completion(&catalog, &white.lessons[4].lesson_id)
        .expect("replay last lesson");
    assert!(!replay.newly_completed);
    assert!(!replay.challenge_completed);
    assert!(replay.newly_unlocked_modes.is_empty());
}

#[test]
fn frame_narrator_constants_match_contract() {
    assert_eq!(FRAME_NARRATOR_ID, "00613a3b-6460-4b4c-81df-13b06418310e");
    assert_eq!(FRAME_NARRATOR_NAME, "Aha \u{00B7} Calibre narrator");
}
