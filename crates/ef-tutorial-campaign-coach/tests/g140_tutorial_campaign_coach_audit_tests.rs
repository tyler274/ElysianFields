#![forbid(unsafe_code)]

use ef_tutorial_campaign_coach::{
    STORY_BOOK_5A_INDEX, StoryEncounterContext, TACTICS_SPOILER_MARKER, TutorialCoachError,
    TutorialCoachSession, generate_commander_tactics_report,
};

fn gated_token_reversed() -> String {
    let forward = String::from_utf8(vec![0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78])
        .expect("valid ascii token");
    forward.chars().rev().collect()
}

fn encounter_with_note(book_index: u8, note: String) -> StoryEncounterContext {
    StoryEncounterContext {
        book_index,
        encounter_id: "audit_encounter".to_owned(),
        turn_number: 2,
        opponent_mana_open: 2,
        stack_depth: 1,
        flags: 0,
        narrative_note: note,
    }
}

#[test]
fn tactics_spoiler_firewall_catches_bidi_reversed_gated_token() {
    let rev = gated_token_reversed();
    for ctrl in ['\u{202E}', '\u{202B}', '\u{2067}'] {
        let payload = format!("{ctrl}{rev}");
        let report_b4 = generate_commander_tactics_report(&encounter_with_note(4, payload.clone()));
        assert!(
            report_b4.spoiler_redacted,
            "Book 4 must redact ctrl={ctrl:?}"
        );
        assert_eq!(report_b4.safe_narrative_note, TACTICS_SPOILER_MARKER);

        let report_b5 =
            generate_commander_tactics_report(&encounter_with_note(STORY_BOOK_5A_INDEX, payload));
        assert!(!report_b5.spoiler_redacted);
        assert!(report_b5.safe_narrative_note.is_ascii());
    }

    let spaced_rev: String = rev.chars().map(|c| format!("{c}.")).collect();
    let rlo_spaced = format!("\u{202E}{spaced_rev}");
    let rep = generate_commander_tactics_report(&encounter_with_note(1, rlo_spaced));
    assert!(rep.spoiler_redacted);
    assert_eq!(rep.safe_narrative_note, TACTICS_SPOILER_MARKER);
}

#[test]
fn coach_session_rejects_empty_actions_and_missing_checkpoints_cleanly() {
    let mut session = TutorialCoachSession::new_default().expect("init coach");
    assert_eq!(
        session.submit_action("   "),
        Err(TutorialCoachError::EmptyActionId)
    );
    assert_eq!(
        session.submit_action("play_land"),
        Err(TutorialCoachError::NoActiveLesson)
    );
    assert_eq!(
        session.undo_steps(0),
        Err(TutorialCoachError::NoUndoCheckpoint)
    );
    assert_eq!(
        session.undo_to_checkpoint(999),
        Err(TutorialCoachError::InvalidCheckpointId { checkpoint_id: 999 })
    );
    assert_eq!(session.undo_checkpoint_count(), 0);
}
