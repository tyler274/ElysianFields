//! Integration tests for the 4-module Commander onboarding lesson track.

use ef_interactive_tutorial_flow::{
    ONBOARDING_MODULE_COUNT, OnboardingModuleId, OnboardingStepOutcome, OnboardingTrackState,
    TOTAL_ONBOARDING_STEPS, default_onboarding_modules,
};

#[test]
fn curriculum_defines_four_modules_and_twelve_steps() {
    let modules = default_onboarding_modules();
    assert_eq!(modules.len(), ONBOARDING_MODULE_COUNT);
    let total_steps: usize = modules.iter().map(|m| m.steps.len()).sum();
    assert_eq!(total_steps, TOTAL_ONBOARDING_STEPS);
    for (idx, module) in modules.iter().enumerate() {
        assert_eq!(module.id, OnboardingModuleId::ALL[idx]);
    }
}

#[test]
fn onboarding_fsm_completes_steps_monotonically_with_forgiving_hints() {
    let mut state = OnboardingTrackState::new(2, 4);
    assert!(!state.is_track_finished());
    assert_eq!(state.progress_bps(), 0);

    // Wrong action yields forgiving RetryHint with zero state loss.
    assert!(matches!(
        state.submit_action(0, "wrong_button"),
        OnboardingStepOutcome::RetryHint { .. }
    ));
    assert_eq!(state.completed_count(), 0);

    // Walk every step in order across all 4 modules.
    for module in default_onboarding_modules() {
        for step in module.steps {
            let outcome = state.submit_action(step.global_index, step.expected_action_id);
            assert!(matches!(
                outcome,
                OnboardingStepOutcome::StepCompleted { .. }
            ));
            // Repeat is idempotent.
            assert_eq!(
                state.submit_action(step.global_index, step.expected_action_id),
                OnboardingStepOutcome::AlreadyCompleted {
                    global_index: step.global_index,
                }
            );
        }
    }

    assert_eq!(state.completed_count(), TOTAL_ONBOARDING_STEPS);
    assert_eq!(state.progress_bps(), 10_000);
    assert!(state.is_track_finished());
    assert_eq!(state.starter_decks_intact, 2);
    assert_eq!(state.learned_designs_retained, 4);
    assert_eq!(state.digest_hex().len(), 16);
}

#[test]
fn skipping_modules_or_entire_tutorial_preserves_starters_and_designs() {
    let mut state = OnboardingTrackState::new(1, 7);
    let _ = state.submit_action(0, "select_smart_auto_pass");
    let before_mask = state.completed_step_mask;

    state.skip_module(OnboardingModuleId::ManaFontAndKeywordPopovers);
    assert_eq!(state.starter_decks_intact, 1);
    assert_eq!(state.learned_designs_retained, 7);
    assert_eq!(state.completed_step_mask, before_mask);

    state.skip_entire_tutorial();
    assert!(state.is_track_finished());
    assert_eq!(state.starter_decks_intact, 1);
    assert_eq!(state.learned_designs_retained, 7);
    assert_eq!(state.completed_step_mask, before_mask);

    // Out-of-bounds step index fails safely.
    assert_eq!(
        state.submit_action(99, "anything"),
        OnboardingStepOutcome::InvalidStepIndex { global_index: 99 }
    );
}
