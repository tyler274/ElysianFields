use ef_tutorial_campaign_coach::lessons::HintTier;
use ef_tutorial_campaign_coach::step_gate_and_skip_unlock_bounds::{
    DEFAULT_HINT_COOLDOWN_MS, StepGateError, TUTORIAL_STEP_GATE_KANI_HARNESS_COUNT,
    TutorialStepGateState, is_feature_unlocked_pure, try_complete_step_pure, try_request_hint_pure,
    try_skip_all_tutorial_pure, tutorial_gate_digest,
};

#[test]
fn step_gate_enforces_strict_monotonic_order_and_blocks_prereq_skip() {
    assert_eq!(TUTORIAL_STEP_GATE_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        TutorialStepGateState::new(0, 100, DEFAULT_HINT_COOLDOWN_MS),
        Err(StepGateError::InvalidTotalSteps { total: 0 })
    );

    let s0 = TutorialStepGateState::new(5, 100, DEFAULT_HINT_COOLDOWN_MS).expect("valid state");
    assert!(!is_feature_unlocked_pure(s0, 3));
    assert_eq!(
        try_complete_step_pure(s0, 2),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 2,
            required: 0,
        })
    );
    assert_eq!(
        try_complete_step_pure(s0, 5),
        Err(StepGateError::OutOfRangeStep {
            requested: 5,
            total: 5,
        })
    );

    let s1 = try_complete_step_pure(s0, 0).expect("step 0 succeeds");
    assert_eq!(s1.current_step, 1);
    assert!(s1.is_step_completed(0));
    assert_eq!(
        try_complete_step_pure(s1, 0),
        Err(StepGateError::AlreadyCompleted { step: 0 })
    );
    assert_eq!(s1.starter_vault_cards, 100);
    assert!(s1.starter_vault_intact);
    assert_ne!(tutorial_gate_digest(&s0), tutorial_gate_digest(&s1));
}

#[test]
fn hint_cooldown_throttles_requests_and_skip_all_preserves_starter_vault() {
    let s0 = TutorialStepGateState::new(4, 100, 3_000).expect("valid state");
    let s1 = try_complete_step_pure(s0, 0).expect("complete step 0");

    let (h1_state, h1_tier) = try_request_hint_pure(s1, 10_000).expect("first hint allowed");
    assert_eq!(h1_tier, HintTier::Nudge);
    assert_eq!(
        try_request_hint_pure(h1_state, 12_000),
        Err(StepGateError::HintOnCooldown {
            remaining_ms: 1_000,
        })
    );
    assert_eq!(
        try_request_hint_pure(h1_state, 5_000),
        Err(StepGateError::HintOnCooldown {
            remaining_ms: 3_000,
        })
    );

    let (_h2_state, h2_tier) =
        try_request_hint_pure(h1_state, 13_000).expect("second hint after cooldown");
    assert_eq!(h2_tier, HintTier::Highlight);

    assert_eq!(
        try_skip_all_tutorial_pure(h1_state, false),
        Err(StepGateError::SkipNotConfirmed)
    );
    let skipped = try_skip_all_tutorial_pure(h1_state, true).expect("confirmed skip-all succeeds");
    assert!(skipped.skipped_all);
    assert_eq!(skipped.current_step, 4);
    assert!(is_feature_unlocked_pure(skipped, 4));
    assert_eq!(skipped.completed_count(), 1);
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(skipped.starter_vault_intact);
}
