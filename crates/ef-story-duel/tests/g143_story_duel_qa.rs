#![forbid(unsafe_code)]

use ef_story_duel::{
    MAX_ENCOUNTER_SCRIPT_STEPS, SPOILER_BOOK_5A_GATE, StoryDuelBoundsError,
    advance_script_step_pure, check_dialogue_line_allowed,
    is_book_5a_restricted_alias_allowed_pure, is_dialogue_gate_unlocked_pure,
    restore_encounter_checkpoint, save_encounter_checkpoint, story_catalog,
    validate_script_step_bounds_pure,
};

#[test]
fn g143_script_bounds_monotonic_advance_and_checkpoint_seal() {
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
    assert_eq!(
        advance_script_step_pure(1, 3, 5),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 1,
            to_step: 3,
        })
    );
    assert_eq!(
        advance_script_step_pure(2, 1, 5),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 2,
            to_step: 1,
        })
    );
    assert_eq!(advance_script_step_pure(2, 3, 5), Ok(3));

    let cp = save_encounter_checkpoint(42, 2, 10, 3, 8, 20, 1).expect("save checkpoint");
    assert_eq!(restore_encounter_checkpoint(&cp), Ok(cp));

    let mut tampered = cp;
    tampered.player_life = tampered.player_life.saturating_add(1);
    assert_eq!(
        restore_encounter_checkpoint(&tampered),
        Err(StoryDuelBoundsError::CheckpointCorrupted)
    );
}

#[test]
fn g143_dialogue_spoiler_gate_and_catalog_ascii_safety() {
    assert!(!is_dialogue_gate_unlocked_pure(1, 5, 1, 6));
    assert!(is_dialogue_gate_unlocked_pure(1, 6, 1, 6));
    assert!(!is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE - 1
    ));
    assert!(is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE
    ));

    assert_eq!(
        check_dialogue_line_allowed(4, 99, 1, 1, true),
        Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book: 4,
            reader_chapter: 99,
        })
    );
    assert!(check_dialogue_line_allowed(5, 1, 1, 1, true).is_ok());

    let catalog = story_catalog();
    assert!(!catalog.is_empty());
    for spec in catalog {
        assert!(spec.encounter_id.is_ascii());
        assert!(spec.title.is_ascii());
        assert!(spec.validate_spoiler_firewall().is_ok());
        for hook in &spec.cue_hooks {
            assert!(hook.caption_preview.is_ascii());
        }
    }
}
