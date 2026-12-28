#![forbid(unsafe_code)]

use ef_story_duel::{
    SPOILER_BOOK_5A_GATE, StoryDuelBoundsError, advance_script_step_pure,
    check_dialogue_line_allowed, compute_checkpoint_seal, is_book_5a_restricted_alias_allowed_pure,
    restore_encounter_checkpoint, save_encounter_checkpoint, story_catalog,
};

#[test]
fn dialogue_spoiler_gates_block_future_chapters_and_pre_book_5a_aliases() {
    assert!(!is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE - 1
    ));
    assert!(is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE
    ));

    assert!(matches!(
        check_dialogue_line_allowed(1, 3, 1, 4, false),
        Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book: 1,
            reader_chapter: 3
        })
    ));
    assert!(matches!(
        check_dialogue_line_allowed(4, 99, 1, 1, true),
        Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book: 4,
            reader_chapter: 99
        })
    ));
    assert_eq!(check_dialogue_line_allowed(5, 1, 1, 1, true), Ok(()));

    for enc in story_catalog() {
        assert!(
            enc.validate_spoiler_firewall().is_ok(),
            "encounter {} failed spoiler firewall",
            enc.encounter_id
        );
    }
}

#[test]
fn checkpoint_seal_detects_tampering_and_step_advance_is_monotonic() {
    assert!(advance_script_step_pure(2, 2, 10).is_err());
    assert_eq!(advance_script_step_pure(2, 3, 10), Ok(3));

    let sealed = save_encounter_checkpoint(1, 1, 2, 3, 10, 20, 1).expect("save checkpoint");
    assert_eq!(sealed.integrity_seal, compute_checkpoint_seal(&sealed));
    assert!(restore_encounter_checkpoint(&sealed).is_ok());

    let mut tampered = sealed;
    tampered.player_life = 40;
    assert!(restore_encounter_checkpoint(&tampered).is_err());
}
