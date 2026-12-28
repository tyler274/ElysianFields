#![forbid(unsafe_code)]
//! G146 spoiler-firewall obfuscation hardening, sequential step gating, and
//! confirmed skip-all starter-vault preservation E2E suite for
//! `ef-tutorial-campaign-coach`.

use ef_tutorial_campaign_coach::{
    ENCOUNTER_FLAG_USING_STARTER_DECK, StepGateError, StoryEncounterContext,
    TACTICS_SPOILER_MARKER, TutorialStepGateState, generate_commander_tactics_report,
    is_feature_unlocked_pure, try_complete_step_pure, try_skip_all_tutorial_pure,
};

#[test]
fn g146_tactics_spoiler_firewall_catches_alm_mvs_math_inv_and_leetspeak() {
    let token = concat!("ni", "hilux");
    for obf in [
        format!("n\u{061C}i\u{180E}h{}lux", "i"),
        format!("n\u{2062}i\u{2063}h{}lux", "i"),
        "n!h|lux".to_owned(),
        format!("Watch for {token} in chapter one."),
    ] {
        let ctx = StoryEncounterContext {
            book_index: 2,
            encounter_id: "belobog-01".to_owned(),
            turn_number: 3,
            opponent_mana_open: 2,
            stack_depth: 1,
            flags: ENCOUNTER_FLAG_USING_STARTER_DECK,
            narrative_note: obf.clone(),
        };
        let report = generate_commander_tactics_report(&ctx);
        assert!(report.spoiler_redacted, "missed spoiler in {obf:?}");
        assert_eq!(report.safe_narrative_note, TACTICS_SPOILER_MARKER);
        assert!(report.safe_narrative_note.is_ascii());
    }
}

#[test]
fn g146_step_gate_and_confirmed_skip_all_preserve_starter_vault() {
    let state = TutorialStepGateState::new(3, 100, 1_000).expect("valid state");
    assert!(!is_feature_unlocked_pure(state, 1));
    assert!(matches!(
        try_complete_step_pure(state, 1),
        Err(StepGateError::PrerequisiteNotMet {
            requested: 1,
            required: 0
        })
    ));
    assert_eq!(
        try_skip_all_tutorial_pure(state, false),
        Err(StepGateError::SkipNotConfirmed)
    );

    let skipped = try_skip_all_tutorial_pure(state, true).expect("confirmed skip");
    assert!(skipped.skipped_all);
    assert!(skipped.starter_vault_intact);
    assert_eq!(skipped.starter_vault_cards, 100);
    assert!(is_feature_unlocked_pure(skipped, 3));
}
