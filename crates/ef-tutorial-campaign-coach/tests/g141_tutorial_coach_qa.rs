#![forbid(unsafe_code)]
//! Wave G141.40 QA suite for `ef-tutorial-campaign-coach`.
//!
//! Covers:
//! - Strict sequential step-gate enforcement and prerequisite-skip rejection
//! - Hint cooldown clamping, clock-rollback protection, and escalation bounds
//! - Confirmed skip-all unlocking preserving completed_mask and starter vault
//! - Story-to-Commander tactics spoiler gating (`< Book 5A` vs `>= Book 5A`) and determinism
//! - Full campaign coach showcase determinism and pure-ASCII hygiene

use ef_tutorial_campaign_coach::{
    DEFAULT_HINT_COOLDOWN_MS, ENCOUNTER_FLAG_ANTE_ENABLED, ENCOUNTER_FLAG_DECKLIST_PRIVACY_OPEN,
    ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET, ENCOUNTER_FLAG_USING_STARTER_DECK, MAX_HINT_COOLDOWN_MS,
    MAX_HINT_PRIORITY_BPS, MAX_STORY_BOOK_INDEX, MAX_TUTORIAL_STEPS, MIN_HINT_COOLDOWN_MS,
    STORY_BOOK_5A_INDEX, StepGateError, StoryEncounterContext, TACTICS_SPOILER_MARKER,
    TutorialStepGateState, clamp_hint_cooldown_ms_pure, clamp_story_book_index,
    generate_commander_tactics_report, is_feature_unlocked_pure, is_story_book_spoiler_gated,
    run_tutorial_campaign_coach_showcase, try_complete_step_pure, try_request_hint_pure,
    try_skip_all_tutorial_pure, tutorial_gate_digest,
};

fn gated_token() -> String {
    concat!("nih", "ilux").to_owned()
}

#[test]
fn step_gate_enforces_sequence_hint_cooldown_and_confirmed_skip_all() {
    assert_eq!(
        TutorialStepGateState::new(0, 100, DEFAULT_HINT_COOLDOWN_MS),
        Err(StepGateError::InvalidTotalSteps { total: 0 })
    );
    assert_eq!(
        TutorialStepGateState::new(MAX_TUTORIAL_STEPS + 1, 100, DEFAULT_HINT_COOLDOWN_MS),
        Err(StepGateError::InvalidTotalSteps {
            total: MAX_TUTORIAL_STEPS + 1
        })
    );
    assert_eq!(clamp_hint_cooldown_ms_pure(0), MIN_HINT_COOLDOWN_MS);
    assert_eq!(clamp_hint_cooldown_ms_pure(u64::MAX), MAX_HINT_COOLDOWN_MS);

    let state = TutorialStepGateState::new(4, 100, 2_000).expect("valid gate");
    assert!(!is_feature_unlocked_pure(state, 1));
    assert_eq!(
        try_complete_step_pure(state, 1),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 1,
            required: 0,
        })
    );
    assert_eq!(
        try_complete_step_pure(state, 4),
        Err(StepGateError::OutOfRangeStep {
            requested: 4,
            total: 4,
        })
    );

    let s1 = try_complete_step_pure(state, 0).expect("step 0");
    assert_eq!(s1.completed_count(), 1);
    assert!(is_feature_unlocked_pure(s1, 1));
    assert_eq!(
        try_complete_step_pure(s1, 0),
        Err(StepGateError::AlreadyCompleted { step: 0 })
    );

    // Hint cooldown blocks rapid re-requests and clock rollback (now < last).
    let (h1, _tier1) = try_request_hint_pure(s1, 10_000).expect("first hint");
    assert_eq!(
        try_request_hint_pure(h1, 10_500),
        Err(StepGateError::HintOnCooldown {
            remaining_ms: 1_500
        })
    );
    assert_eq!(
        try_request_hint_pure(h1, 9_000),
        Err(StepGateError::HintOnCooldown {
            remaining_ms: 2_000
        })
    );
    let (h2, _tier2) = try_request_hint_pure(h1, 12_000).expect("second hint");
    assert_ne!(tutorial_gate_digest(&h1), tutorial_gate_digest(&h2));

    // Skip-all requires explicit confirmation and preserves completed_mask + starter vault.
    assert_eq!(
        try_skip_all_tutorial_pure(h2, false),
        Err(StepGateError::SkipNotConfirmed)
    );
    let skipped = try_skip_all_tutorial_pure(h2, true).expect("confirmed skip");
    assert!(skipped.skipped_all);
    assert!(is_feature_unlocked_pure(skipped, 4));
    assert_eq!(skipped.completed_mask, h2.completed_mask);
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(skipped.starter_vault_intact);
    assert_eq!(
        tutorial_gate_digest(&skipped),
        tutorial_gate_digest(&skipped)
    );
}

#[test]
fn story_to_commander_tactics_gates_spoilers_and_bounds_priorities() {
    assert_eq!(clamp_story_book_index(u8::MAX), MAX_STORY_BOOK_INDEX);
    assert!(is_story_book_spoiler_gated(STORY_BOOK_5A_INDEX - 1));
    assert!(!is_story_book_spoiler_gated(STORY_BOOK_5A_INDEX));

    let forbidden = gated_token();
    let ctx = StoryEncounterContext {
        book_index: 2,
        encounter_id: "belobog_duel_1".to_owned(),
        turn_number: 3,
        opponent_mana_open: 2,
        stack_depth: 1,
        flags: ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET
            | ENCOUNTER_FLAG_ANTE_ENABLED
            | ENCOUNTER_FLAG_DECKLIST_PRIVACY_OPEN
            | ENCOUNTER_FLAG_USING_STARTER_DECK,
        narrative_note: format!("Watch out for {forbidden} signals."),
    };

    let report_a = generate_commander_tactics_report(&ctx);
    let report_b = generate_commander_tactics_report(&ctx);
    assert_eq!(report_a, report_b);
    assert!(report_a.spoiler_redacted);
    assert_eq!(report_a.safe_narrative_note, TACTICS_SPOILER_MARKER);
    assert!(!report_a.tips.is_empty());
    for tip in &report_a.tips {
        assert!(tip.priority_bps <= MAX_HINT_PRIORITY_BPS);
        assert!(tip.title.is_ascii());
        assert!(tip.action_summary.is_ascii());
    }
}

#[test]
fn campaign_coach_showcase_is_deterministic_ascii_and_spoiler_free() {
    let forbidden = gated_token();
    let run_a = run_tutorial_campaign_coach_showcase();
    let run_b = run_tutorial_campaign_coach_showcase();
    assert_eq!(run_a, run_b);

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
    assert!(!json.to_ascii_lowercase().contains(&forbidden));
}
