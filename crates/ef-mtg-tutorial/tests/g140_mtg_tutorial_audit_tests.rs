#![forbid(unsafe_code)]

//! Regression tests for G140.495 `ef-mtg-tutorial` audit hardening:
//! bounded director snapshot restore, dangling lesson rejection, completed-lesson
//! deduplication, and control/BiDi/length sanitization in gentle recovery prompts.

use ef_mtg_tutorial::{
    CommanderScenarioDeckState, CommanderScenarioId, DirectorError, GuidanceDirector,
    GuidanceLevel, HintTriggerReason, LessonId, MAX_DIRECTOR_SNAPSHOT_BYTES, PlayerEvent,
    ScenarioAction, StepEvalOutcome, TutorialCurriculum,
};

#[test]
fn director_snapshot_restore_rejects_oversized_and_dangling_lessons_and_dedups_completed() {
    let oversized = " ".repeat(MAX_DIRECTOR_SNAPSHOT_BYTES + 1);
    let err = match GuidanceDirector::from_snapshot_json(&oversized) {
        Ok(_) => panic!("oversized snapshot must fail closed"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        DirectorError::SnapshotTooLarge { bytes, max }
            if bytes == MAX_DIRECTOR_SNAPSHOT_BYTES + 1 && max == MAX_DIRECTOR_SNAPSHOT_BYTES
    ));

    // Dangling current_lesson absent from the embedded empty curriculum must fail closed.
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    if let Err(err) = director.start_lesson(LessonId::ManaAndCasting) {
        panic!("expected start_lesson to succeed: {err}");
    }
    let json = match director.to_snapshot_json() {
        Ok(s) => s,
        Err(err) => panic!("expected snapshot serialization: {err}"),
    };
    let mut value: serde_json::Value = match serde_json::from_str(&json) {
        Ok(v) => v,
        Err(err) => panic!("expected valid json: {err}"),
    };
    value["curriculum"] = match serde_json::to_value(TutorialCurriculum::new(Vec::new())) {
        Ok(v) => v,
        Err(err) => panic!("serialize empty curriculum: {err}"),
    };
    let dangling_json = match serde_json::to_string(&value) {
        Ok(s) => s,
        Err(err) => panic!("serialize dangling json: {err}"),
    };
    assert!(matches!(
        GuidanceDirector::from_snapshot_json(&dangling_json),
        Err(DirectorError::UnknownLesson {
            lesson: LessonId::ManaAndCasting
        })
    ));

    // Duplicate entries in completed_lessons are deduplicated in first-seen order.
    let mut dup_value: serde_json::Value = match serde_json::from_str(&json) {
        Ok(v) => v,
        Err(err) => panic!("expected valid json: {err}"),
    };
    dup_value["completed_lessons"] = serde_json::json!([
        "mana_and_casting",
        "combat_and_blocking",
        "mana_and_casting"
    ]);
    let dup_json = match serde_json::to_string(&dup_value) {
        Ok(s) => s,
        Err(err) => panic!("serialize dup json: {err}"),
    };
    let restored = match GuidanceDirector::from_snapshot_json(&dup_json) {
        Ok(d) => d,
        Err(err) => panic!("expected restore with dedup: {err}"),
    };
    assert_eq!(
        restored.completed_lessons(),
        &[LessonId::ManaAndCasting, LessonId::CombatAndBlocking]
    );
}

#[test]
fn gentle_recovery_sanitizes_control_bidi_zero_width_and_oversized_inputs() {
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    if let Err(err) = director.start_lesson(LessonId::ManaAndCasting) {
        panic!("start_lesson failed: {err}");
    }

    let evil_attempt = format!("attack\r\n\t\x1b[31m\u{202E}\u{200B}{}", "a".repeat(400));
    let evil_reason = format!("phase\u{2066}\u{FEFF}\0mismatch {}", "b".repeat(400));
    let Some((reason_kind, prompt)) = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: evil_attempt,
        reason: evil_reason,
    }) else {
        panic!("HandHeld mode must emit gentle recovery prompt");
    };
    assert_eq!(reason_kind, HintTriggerReason::GentleRecovery);
    let body = &prompt.plain_language_explanation;
    assert!(!body.contains('\r'));
    assert!(!body.contains('\n'));
    assert!(!body.contains('\t'));
    assert!(!body.contains('\x1b'));
    assert!(!body.contains('\0'));
    assert!(!body.contains('\u{202E}'));
    assert!(!body.contains('\u{200B}'));
    assert!(!body.contains('\u{2066}'));
    assert!(!body.contains('\u{FEFF}'));
    // Oversized fragments are bounded (256 chars each + boilerplate + recovery hint).
    assert!(body.chars().count() < 800);
}

#[test]
fn commander_scenario_rejects_colorless_card_as_positive_subset_drill_and_handles_max_tax() {
    let mut state = CommanderScenarioDeckState::new(u8::MAX);
    assert_eq!(state.active_seat, 3);
    assert!(matches!(
        state.evaluate_step(
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            0,
            ScenarioAction::VerifyCommanderTax {
                prior_casts: u32::MAX,
                submitted_tax: u32::MAX,
            },
        ),
        StepEvalOutcome::Passed { .. }
    ));
    assert!(matches!(
        state.evaluate_step(
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            1,
            ScenarioAction::CheckColorIdentity {
                commander_mask: 0b11,
                card_mask: 0,
                submitted_legal: true,
            },
        ),
        StepEvalOutcome::Incorrect { .. }
    ));
}
