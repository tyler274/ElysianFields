#![forbid(unsafe_code)]
//! Wave G141.40 QA suite for `ef-interactive-tutorial-flow`.
//!
//! Covers:
//! - Full 4-module / 12-step Commander onboarding track completion, retry hints, and bounds
//! - Skip-module / skip-entire-tutorial preserving starter decks and learned gem designs
//! - Pure bitmask helpers (`latch_completed_step`, `model_skip_tutorial_transition`)
//! - 5-chapter interactive showcase determinism and zero spoiler leakage

use ef_interactive_tutorial_flow::{
    ONBOARDING_MODULE_COUNT, OnboardingModuleId, OnboardingStepOutcome, OnboardingTrackState,
    STEPS_PER_ONBOARDING_MODULE, TOTAL_ONBOARDING_STEPS, default_onboarding_modules,
    latch_completed_step, model_skip_tutorial_transition, onboarding_fnv1a_64,
    showcase_interactive_tutorial,
};

fn gated_token() -> String {
    concat!("nih", "ilux").to_owned()
}

#[test]
fn onboarding_track_completes_deterministically_and_rejects_bad_steps() {
    let modules = default_onboarding_modules();
    assert_eq!(modules.len(), ONBOARDING_MODULE_COUNT);
    for m in &modules {
        assert_eq!(m.steps.len(), STEPS_PER_ONBOARDING_MODULE);
    }

    let mut track_a = OnboardingTrackState::new(3, 5);
    let mut track_b = OnboardingTrackState::new(3, 5);

    // Out-of-range step index fails closed without changing state.
    assert!(matches!(
        track_a.submit_action(TOTAL_ONBOARDING_STEPS, "bogus"),
        OnboardingStepOutcome::InvalidStepIndex {
            global_index: TOTAL_ONBOARDING_STEPS
        }
    ));
    assert_eq!(track_a.digest_hex(), track_b.digest_hex());

    // Wrong action yields zero-penalty retry hint without latching completion.
    let first = &modules[0].steps[0];
    assert!(matches!(
        track_a.submit_action(first.global_index, "wrong_action"),
        OnboardingStepOutcome::RetryHint { .. }
    ));
    assert_eq!(track_a.completed_step_mask, 0);

    // Completing all 12 steps latches every bit idempotently.
    for m in &modules {
        for step in &m.steps {
            let outcome_a = track_a.submit_action(step.global_index, step.expected_action_id);
            let outcome_b = track_b.submit_action(step.global_index, step.expected_action_id);
            assert!(matches!(
                outcome_a,
                OnboardingStepOutcome::StepCompleted { .. }
            ));
            assert_eq!(outcome_a, outcome_b);

            // Re-submitting is idempotent.
            assert!(matches!(
                track_a.submit_action(step.global_index, step.expected_action_id),
                OnboardingStepOutcome::AlreadyCompleted { .. }
            ));
        }
    }

    assert!(track_a.is_track_finished());
    assert_eq!(track_a.starter_decks_intact, 3);
    assert_eq!(track_a.learned_designs_retained, 5);
    assert_eq!(track_a.digest_hex(), track_b.digest_hex());
    assert_ne!(onboarding_fnv1a_64(b"ef-tutorial"), 0);
}

#[test]
fn skipping_modules_or_entire_tutorial_preserves_starters_and_designs() {
    let mut track = OnboardingTrackState::new(2, 7);
    assert!(!track.is_track_finished());

    track.skip_module(OnboardingModuleId::AutoPassAndStackInterrupt);
    assert_eq!(track.starter_decks_intact, 2);
    assert_eq!(track.learned_designs_retained, 7);
    assert!(!track.is_track_finished());

    track.skip_entire_tutorial();
    assert!(track.is_track_finished());
    assert_eq!(track.starter_decks_intact, 2);
    assert_eq!(track.learned_designs_retained, 7);

    // Pure helpers stay bounded and never drop starters or designs.
    assert_eq!(latch_completed_step(0, TOTAL_ONBOARDING_STEPS + 10), 0);
    assert_eq!(latch_completed_step(0, 0), 1);
    assert_eq!(
        model_skip_tutorial_transition(4, 9, 0b0001, 0b1111_0010),
        (4, 9, 0b0011)
    );
}

#[test]
fn interactive_showcase_is_deterministic_ascii_and_spoiler_free() {
    let forbidden = gated_token();
    let run_a = showcase_interactive_tutorial();
    let run_b = showcase_interactive_tutorial();
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.chapter_results.len(), 5);

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
    assert!(!json.to_ascii_lowercase().contains(&forbidden));
}
