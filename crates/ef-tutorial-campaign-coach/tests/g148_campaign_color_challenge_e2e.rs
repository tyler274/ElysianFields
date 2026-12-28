//! G148.34 E2E tests for `ef-tutorial-campaign-coach`: monotonic step gate
//! progression, explicit skip-all confirmation, spoiler-gated tactics report,
//! and deterministic campaign showcase digest.

#![forbid(unsafe_code)]

use ef_tutorial_campaign_coach::{
    DEFAULT_HINT_COOLDOWN_MS, ENCOUNTER_FLAG_ANTE_ENABLED, ENCOUNTER_FLAG_USING_STARTER_DECK,
    StepGateError, StoryEncounterContext, TutorialStepGateState, generate_commander_tactics_report,
    is_feature_unlocked_pure, run_tutorial_campaign_coach_showcase, try_complete_step_pure,
    try_skip_all_tutorial_pure, tutorial_gate_digest,
};

#[test]
fn tutorial_step_gate_progression_skip_confirm_and_vault_safety() {
    let initial =
        TutorialStepGateState::new(5, 100, DEFAULT_HINT_COOLDOWN_MS).expect("valid gate state");
    let mut state = initial;

    assert!(!is_feature_unlocked_pure(state, 3));
    assert_eq!(
        try_complete_step_pure(state, 2),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 2,
            required: 0
        })
    );
    assert_eq!(
        try_skip_all_tutorial_pure(state, false),
        Err(StepGateError::SkipNotConfirmed)
    );

    for step in 0..5 {
        state = try_complete_step_pure(state, step).expect("monotonic step ok");
    }
    assert!(is_feature_unlocked_pure(state, 5));
    assert_eq!(state.starter_vault_cards, 100);
    assert!(state.starter_vault_intact);

    let d1 = tutorial_gate_digest(&state);
    let skipped = try_skip_all_tutorial_pure(initial, true).expect("confirmed skip ok");
    assert!(skipped.skipped_all);
    assert!(is_feature_unlocked_pure(skipped, 5));
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(skipped.starter_vault_intact);
    assert_ne!(d1, tutorial_gate_digest(&skipped));
}

#[test]
fn color_challenge_tactics_and_campaign_showcase_are_deterministic() {
    let ctx = StoryEncounterContext {
        book_index: 1,
        encounter_id: "belobog-intro".to_owned(),
        turn_number: 2,
        opponent_mana_open: 2,
        stack_depth: 1,
        flags: ENCOUNTER_FLAG_ANTE_ENABLED | ENCOUNTER_FLAG_USING_STARTER_DECK,
        narrative_note: "First encounter teaches mana curve and response windows.".to_owned(),
    };
    let r1 = generate_commander_tactics_report(&ctx);
    let r2 = generate_commander_tactics_report(&ctx);
    assert_eq!(r1.digest_fnv1a64, r2.digest_fnv1a64);
    assert!(!r1.tips.is_empty());

    let s1 = run_tutorial_campaign_coach_showcase();
    let s2 = run_tutorial_campaign_coach_showcase();
    assert_eq!(s1.report_digest, s2.report_digest);
    assert!(s1.undo_parity_verified);
}
