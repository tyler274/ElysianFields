#![forbid(unsafe_code)]

use ef_interactive_tutorial_flow::{
    InteractiveTutorialEngine, OnboardingModuleId, OnboardingStepOutcome, OnboardingTrackState,
    TOTAL_ONBOARDING_STEPS, latch_completed_step, model_skip_tutorial_transition,
    showcase_interactive_tutorial,
};

#[test]
fn onboarding_progress_and_skip_preserve_starters_and_learned_designs() {
    let mut state = OnboardingTrackState::new(3, 5);
    assert_eq!(latch_completed_step(0, TOTAL_ONBOARDING_STEPS), 0);
    assert!(matches!(
        state.submit_action(TOTAL_ONBOARDING_STEPS, "noop"),
        OnboardingStepOutcome::InvalidStepIndex { .. }
    ));

    let (starters, designs, mask) = model_skip_tutorial_transition(3, 5, 0b0001, 0b1111_0010);
    assert_eq!(starters, 3);
    assert_eq!(designs, 5);
    assert_eq!(mask, 0b0011);

    state.skip_module(OnboardingModuleId::AutoPassAndStackInterrupt);
    assert_eq!(state.starter_decks_intact, 3);
    assert_eq!(state.learned_designs_retained, 5);

    state.skip_entire_tutorial();
    assert_eq!(state.starter_decks_intact, 3);
    assert_eq!(state.learned_designs_retained, 5);
    assert_eq!(state.skipped_modules_mask, 0b1111);
}

#[test]
fn tutorial_engine_skip_and_showcase_are_deterministic_and_zero_penalty() {
    let mut engine = InteractiveTutorialEngine::new();
    engine.skip_tutorial();
    assert!(engine.is_skipped());

    let s1 = showcase_interactive_tutorial();
    let s2 = showcase_interactive_tutorial();
    assert_eq!(s1, s2);
    assert_eq!(s1.chapter_results.len(), 5);
}
