//! G146.51 E2E tests for `ef-story-duel`.
//!
//! Covers Book 5A spoiler gates, full encounter catalog firewall hygiene,
//! monotonic script step advancement, and tamper-evident checkpoint seals.

#![forbid(unsafe_code)]

use ef_story_duel::{
    SPOILER_BOOK_5A_GATE, StoryDuelBoundsError, advance_script_step_pure,
    check_dialogue_line_allowed, compute_checkpoint_seal, is_book_5a_restricted_alias_allowed_pure,
    restore_encounter_checkpoint, save_encounter_checkpoint, story_catalog,
};

#[test]
fn story_duel_catalog_firewall_and_checkpoint_invariants_hold() {
    assert!(!is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE - 1
    ));
    assert!(is_book_5a_restricted_alias_allowed_pure(
        SPOILER_BOOK_5A_GATE
    ));

    assert!(matches!(
        check_dialogue_line_allowed(4, 10, 1, 1, true),
        Err(StoryDuelBoundsError::SpoilerGateBlocked {
            reader_book: 4,
            reader_chapter: 10
        })
    ));
    assert_eq!(check_dialogue_line_allowed(5, 1, 1, 1, true), Ok(()));

    let catalog = story_catalog();
    assert!(!catalog.is_empty());
    for encounter in catalog {
        assert!(
            encounter.validate_spoiler_firewall().is_ok(),
            "encounter {} tripped spoiler firewall",
            encounter.encounter_id
        );
    }

    assert_eq!(advance_script_step_pure(0, 1, 10), Ok(1));
    assert!(advance_script_step_pure(1, 3, 10).is_err());
    assert!(advance_script_step_pure(1, 1, 10).is_err());

    let cp = save_encounter_checkpoint(7, 2, 3, 4, 12, 20, 2).expect("save cp");
    assert_eq!(cp.integrity_seal, compute_checkpoint_seal(&cp));
    assert_eq!(restore_encounter_checkpoint(&cp), Ok(cp));

    let mut bad = cp;
    bad.boss_phase = 3;
    assert_eq!(
        restore_encounter_checkpoint(&bad),
        Err(StoryDuelBoundsError::CheckpointCorrupted)
    );
}
