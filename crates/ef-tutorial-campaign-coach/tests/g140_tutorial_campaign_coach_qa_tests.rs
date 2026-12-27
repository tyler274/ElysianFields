//! Integration QA tests for `ef-tutorial-campaign-coach` covering onboarding
//! step gating, hint cooldown clamping & tier ceiling, skip-all vault safety,
//! completion persistence checksums, and deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_tutorial_campaign_coach::{
    CommanderTacticDomain, DEFAULT_HINT_COOLDOWN_MS, HintTier, MAX_HINT_COOLDOWN_MS,
    MAX_HINT_PRIORITY_BPS, MAX_STORY_BOOK_INDEX, MAX_TUTORIAL_STEPS, MIN_HINT_COOLDOWN_MS,
    STORY_BOOK_5A_INDEX, StepGateError, TutorialStepGateState, clamp_hint_cooldown_ms_pure,
    clamp_story_book_index, compute_hint_priority_bps, is_feature_unlocked_pure,
    is_story_book_spoiler_gated, run_tutorial_campaign_coach_showcase,
    run_tutorial_campaign_coach_showcase_json, try_complete_step_pure, try_request_hint_pure,
    try_skip_all_tutorial_pure, tutorial_gate_digest,
};

#[test]
fn step_gating_prerequisite_skip_and_vault_preservation_hold() {
    assert_eq!(
        TutorialStepGateState::new(0, 100, DEFAULT_HINT_COOLDOWN_MS),
        Err(StepGateError::InvalidTotalSteps { total: 0 })
    );
    assert!(
        TutorialStepGateState::new(MAX_TUTORIAL_STEPS + 1, 100, DEFAULT_HINT_COOLDOWN_MS).is_err()
    );

    let s0 = TutorialStepGateState::new(4, 100, DEFAULT_HINT_COOLDOWN_MS).expect("valid gate");
    assert!(!is_feature_unlocked_pure(s0, 1));
    assert_eq!(
        try_complete_step_pure(s0, 2),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 2,
            required: 0,
        })
    );
    assert_eq!(
        try_complete_step_pure(s0, 4),
        Err(StepGateError::OutOfRangeStep {
            requested: 4,
            total: 4,
        })
    );

    let s1 = try_complete_step_pure(s0, 0).expect("step 0");
    let s2 = try_complete_step_pure(s1, 1).expect("step 1");
    assert_eq!(s2.completed_count(), 2);
    assert!(is_feature_unlocked_pure(s2, 2));
    assert_eq!(
        try_complete_step_pure(s2, 1),
        Err(StepGateError::AlreadyCompleted { step: 1 })
    );
    assert_ne!(tutorial_gate_digest(&s0), tutorial_gate_digest(&s2));

    // Unconfirmed skip-all fails closed; confirmed skip-all preserves starter vault intact.
    assert_eq!(
        try_skip_all_tutorial_pure(s2, false),
        Err(StepGateError::SkipNotConfirmed)
    );
    let skipped = try_skip_all_tutorial_pure(s2, true).expect("confirmed skip");
    assert!(skipped.skipped_all);
    assert!(is_feature_unlocked_pure(skipped, 4));
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(skipped.starter_vault_intact);
    assert_eq!(skipped.completed_count(), 2);
}

#[test]
fn hint_cooldown_clamping_and_ceiling_escalation_hold() {
    assert_eq!(clamp_hint_cooldown_ms_pure(0), MIN_HINT_COOLDOWN_MS);
    assert_eq!(clamp_hint_cooldown_ms_pure(u64::MAX), MAX_HINT_COOLDOWN_MS);
    assert_eq!(clamp_hint_cooldown_ms_pure(5_000), 5_000);

    let mut state = TutorialStepGateState::new(3, 100, 2_000).expect("gate");
    let mut tiers = Vec::new();
    let mut now = 10_000_u64;

    for i in 0..6 {
        let (next, tier) = try_request_hint_pure(state, now).expect("hint allowed");
        tiers.push(tier);
        // Immediate retry before cooldown elapses fails closed.
        assert_eq!(
            try_request_hint_pure(next, now + 500),
            Err(StepGateError::HintOnCooldown {
                remaining_ms: 1_500
            })
        );
        // Backwards clock tick also stays throttled.
        if i == 0 {
            assert_eq!(
                try_request_hint_pure(next, now - 5_000),
                Err(StepGateError::HintOnCooldown {
                    remaining_ms: 2_000
                })
            );
        }
        state = next;
        now += 2_000;
    }

    assert_eq!(
        tiers,
        vec![
            HintTier::Nudge,
            HintTier::Highlight,
            HintTier::Explain,
            HintTier::AutoDemonstrate,
            HintTier::AutoDemonstrate,
            HintTier::AutoDemonstrate,
        ]
    );
}

#[test]
fn showcase_persistence_digest_and_tactics_spoiler_bounds_hold() {
    let rep_a = run_tutorial_campaign_coach_showcase();
    let rep_b = run_tutorial_campaign_coach_showcase();
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.lessons_completed, 5);
    assert!(rep_a.hint_escalation_verified);
    assert!(rep_a.undo_parity_verified);
    assert!(rep_a.save_profile_verified);
    assert_ne!(rep_a.save_checksum_fnv1a64, 0);
    assert_ne!(rep_a.report_digest, 0);

    let json = run_tutorial_campaign_coach_showcase_json().expect("showcase json");
    assert!(json.is_ascii());

    // Story-to-commander tactics spoiler gate and priority bounds.
    assert_eq!(clamp_story_book_index(0), 0);
    assert_eq!(clamp_story_book_index(u8::MAX), MAX_STORY_BOOK_INDEX);
    assert!(is_story_book_spoiler_gated(STORY_BOOK_5A_INDEX - 1));
    assert!(!is_story_book_spoiler_gated(STORY_BOOK_5A_INDEX));
    assert!(
        compute_hint_priority_bps(
            CommanderTacticDomain::StackInterruptHold,
            u16::MAX,
            u16::MAX
        ) <= MAX_HINT_PRIORITY_BPS
    );
}
