#![forbid(unsafe_code)]

//! G144 QA verifying tutorial step-gate sequential monotonicity, hint cooldown
//! throttling, confirmed skip-all starter vault preservation, and digest determinism.

use ef_tutorial_campaign_coach::{
    MAX_HINT_COOLDOWN_MS, MAX_TUTORIAL_STEPS, MIN_HINT_COOLDOWN_MS, StepGateError,
    TutorialStepGateState, clamp_hint_cooldown_ms_pure, is_feature_unlocked_pure,
    try_complete_step_pure, try_request_hint_pure, try_skip_all_tutorial_pure,
    tutorial_gate_digest,
};

#[test]
fn step_gate_hint_cooldown_and_skip_all_preserve_starter_vault() {
    assert_eq!(clamp_hint_cooldown_ms_pure(0), MIN_HINT_COOLDOWN_MS);
    assert_eq!(clamp_hint_cooldown_ms_pure(u64::MAX), MAX_HINT_COOLDOWN_MS);
    assert!(matches!(
        TutorialStepGateState::new(0, 100, 1_000),
        Err(StepGateError::InvalidTotalSteps { total: 0 })
    ));
    assert!(matches!(
        TutorialStepGateState::new(MAX_TUTORIAL_STEPS + 1, 100, 1_000),
        Err(StepGateError::InvalidTotalSteps { .. })
    ));

    let s0 = TutorialStepGateState::new(4, 100, 4_000).expect("valid gate state");
    assert!(matches!(
        try_complete_step_pure(s0, 1),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 1,
            required: 0
        })
    ));
    let s1 = try_complete_step_pure(s0, 0).expect("step 0");
    assert_eq!(s1.completed_count(), 1);
    assert!(is_feature_unlocked_pure(s1, 1));
    assert!(!is_feature_unlocked_pure(s1, 2));

    let (h1, _) = try_request_hint_pure(s1, 10_000).expect("first hint allowed");
    assert!(matches!(
        try_request_hint_pure(h1, 11_000),
        Err(StepGateError::HintOnCooldown { .. })
    ));
    assert!(try_request_hint_pure(h1, 14_000).is_ok());

    assert!(matches!(
        try_skip_all_tutorial_pure(s1, false),
        Err(StepGateError::SkipNotConfirmed)
    ));
    let skipped = try_skip_all_tutorial_pure(s1, true).expect("confirmed skip");
    assert!(skipped.skipped_all);
    assert!(skipped.starter_vault_intact);
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(is_feature_unlocked_pure(skipped, 4));
    assert_eq!(
        tutorial_gate_digest(&skipped),
        tutorial_gate_digest(&skipped)
    );
    assert_ne!(tutorial_gate_digest(&s1), tutorial_gate_digest(&skipped));
}
