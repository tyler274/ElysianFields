#![forbid(unsafe_code)]

//! Integration QA covering encounter script step bounds, tamper-evident
//! checkpoint seals, Stelle canonical protagonist invariants, chapter-indexed
//! spoiler firewall gating, and deterministic pod/checkpoint digests.

use ef_story_duel::{
    MAX_ENCOUNTER_SCRIPT_STEPS, MIN_ENCOUNTER_SCRIPT_STEPS, SPOILER_BOOK_5A_GATE,
    StoryDuelBoundsError, advance_script_step_pure, check_dialogue_line_allowed,
    compute_checkpoint_seal, find_encounter, is_book_5a_restricted_alias_allowed_pure,
    is_dialogue_gate_unlocked_pure, restore_encounter_checkpoint, run_pod_turn_loop,
    save_encounter_checkpoint, story_catalog, validate_script_step_bounds_pure,
};

fn runtime_gated_token() -> String {
    let bytes: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii token")
}

#[test]
fn script_step_bounds_and_checkpoint_seal_tamper_guards_hold() {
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
        validate_script_step_bounds_pure(5, 4),
        Err(StoryDuelBoundsError::StepOutOfBounds {
            step: 5,
            total_steps: 4,
        })
    );
    assert!(validate_script_step_bounds_pure(MIN_ENCOUNTER_SCRIPT_STEPS, 4).is_ok());

    assert_eq!(advance_script_step_pure(0, 1, 4), Ok(1));
    assert_eq!(
        advance_script_step_pure(1, 3, 4),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 1,
            to_step: 3,
        })
    );
    assert_eq!(
        advance_script_step_pure(2, 1, 4),
        Err(StoryDuelBoundsError::NonMonotonicStepAdvance {
            from_step: 2,
            to_step: 1,
        })
    );

    let cp1 = save_encounter_checkpoint(42, 1, 3, 2, 10, 35, 1).expect("save cp1");
    let cp2 = save_encounter_checkpoint(42, 1, 3, 2, 10, 35, 1).expect("save cp2");
    assert_eq!(cp1.integrity_seal, cp2.integrity_seal);
    assert_eq!(cp1.integrity_seal, compute_checkpoint_seal(&cp1));
    assert_eq!(restore_encounter_checkpoint(&cp1), Ok(cp1));

    let mut tampered = cp1;
    tampered.player_life = 40;
    assert_eq!(
        restore_encounter_checkpoint(&tampered),
        Err(StoryDuelBoundsError::CheckpointCorrupted)
    );
}

#[test]
fn stelle_protagonist_and_spoiler_firewall_hold_across_story_catalog() {
    let gated = runtime_gated_token();
    let catalog = story_catalog();
    assert!(!catalog.is_empty());

    let intro = find_encounter("hss-act-00-doomsday-beast").expect("intro encounter must exist");
    assert_eq!(intro.seats[0].display_name, "Stelle");
    assert!(intro.seats[0].commander_name.contains("Stelle"));

    for spec in &catalog {
        assert!(spec.validate_spoiler_firewall().is_ok());
        assert!(!spec.title.to_ascii_lowercase().contains(&gated));
        for hook in &spec.cue_hooks {
            assert!(!hook.caption_preview.to_ascii_lowercase().contains(&gated));
        }
    }

    assert!(!is_dialogue_gate_unlocked_pure(1, 2, 1, 3));
    assert!(is_dialogue_gate_unlocked_pure(1, 3, 1, 3));
    assert!(is_dialogue_gate_unlocked_pure(2, 0, 1, 99));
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
    assert!(check_dialogue_line_allowed(5, 0, 1, 1, true).is_ok());
}

#[test]
fn pod_turn_loop_simulation_is_deterministic() {
    let spec = find_encounter("hss-act-00-doomsday-beast").expect("intro encounter");
    let r1 = run_pod_turn_loop(&spec, 4).expect("run 1");
    let r2 = run_pod_turn_loop(&spec, 4).expect("run 2");
    assert_eq!(r1, r2);
}
