use ef_story_duel::{
    MAX_ENCOUNTER_SCRIPT_STEPS, SPOILER_BOOK_5A_GATE, StoryDuelBoundsError,
    advance_script_step_pure, check_dialogue_line_allowed, restore_encounter_checkpoint,
    save_encounter_checkpoint, validate_script_step_bounds_pure,
};

#[test]
fn script_step_bounds_enforce_strict_monotonic_progression() {
    assert_eq!(
        validate_script_step_bounds_pure(0, 0),
        Err(StoryDuelBoundsError::InvalidScriptStepCount { total_steps: 0 })
    );
    assert_eq!(
        validate_script_step_bounds_pure(0, MAX_ENCOUNTER_SCRIPT_STEPS + 1),
        Err(StoryDuelBoundsError::InvalidScriptStepCount {
            total_steps: MAX_ENCOUNTER_SCRIPT_STEPS + 1,
        })
    );
    assert_eq!(advance_script_step_pure(0, 1, 5), Ok(1));
    assert_eq!(
        advance_script_step_pure(1, 3, 5),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 1,
            to_step: 3,
        })
    );
    assert_eq!(
        advance_script_step_pure(3, 2, 5),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 3,
            to_step: 2,
        })
    );
    assert_eq!(
        advance_script_step_pure(5, 6, 5),
        Err(StoryDuelBoundsError::StepOutOfBounds {
            step: 6,
            total_steps: 5,
        })
    );
}

#[test]
fn checkpoint_seal_detects_tampering_and_spoiler_gate_blocks_leaks() {
    let cp = save_encounter_checkpoint(42, 2, 7, 3, 10, 34, 2).expect("valid checkpoint");
    assert_eq!(restore_encounter_checkpoint(&cp), Ok(cp));

    let mut tampered = cp;
    tampered.player_life = 40;
    assert_eq!(
        restore_encounter_checkpoint(&tampered),
        Err(StoryDuelBoundsError::CheckpointCorrupted)
    );

    assert_eq!(check_dialogue_line_allowed(2, 7, 2, 5, false), Ok(()));
    assert!(check_dialogue_line_allowed(2, 4, 2, 5, false).is_err());
    assert!(check_dialogue_line_allowed(SPOILER_BOOK_5A_GATE - 1, 99, 1, 0, true).is_err());
    assert_eq!(
        check_dialogue_line_allowed(SPOILER_BOOK_5A_GATE, 0, 1, 0, true),
        Ok(())
    );
}
