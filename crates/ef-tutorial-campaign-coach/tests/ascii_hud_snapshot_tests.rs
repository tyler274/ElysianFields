#![forbid(unsafe_code)]

use ef_tutorial_campaign_coach::{
    CoachLessonKind, StepEvaluation, TutorialCoachSession, canonical_coach_lessons,
    run_tutorial_campaign_coach_showcase, run_tutorial_campaign_coach_showcase_json,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

#[test]
fn canonical_lessons_and_hints_are_pure_ascii() {
    let lessons = canonical_coach_lessons();
    assert_eq!(lessons.len(), 5);

    for lesson in &lessons {
        let slug = lesson.kind.slug();
        assert_ascii_safe(&format!("{slug}.title"), &lesson.title);
        assert_ascii_safe(&format!("{slug}.story_setting"), &lesson.story_setting);
        assert_ascii_safe(&format!("{slug}.guide_speaker"), &lesson.guide_speaker);
        assert_ascii_safe(
            &format!("{slug}.linked_encounter_id"),
            &lesson.linked_encounter_id,
        );
        assert_ascii_safe(
            &format!("{slug}.linked_boss_name"),
            &lesson.linked_boss_name,
        );
        assert_ascii_safe(&format!("{slug}.focus_summary"), &lesson.focus_summary);

        for step in &lesson.steps {
            let sid = &step.step_id;
            assert_ascii_safe(
                &format!("{sid}.expected_action_id"),
                &step.expected_action_id,
            );
            assert_ascii_safe(
                &format!("{sid}.suggested_action_label"),
                &step.suggested_action_label,
            );
            assert_ascii_safe(&format!("{sid}.cr_reference"), &step.cr_reference);
            assert_ascii_safe(&format!("{sid}.recovery_hint"), &step.recovery_hint);
            assert_ascii_safe(&format!("{sid}.hints.nudge"), &step.hints.nudge);
            assert!(
                step.hints.nudge.contains(" - check the "),
                "nudge hint must use ASCII dash separator (got {:?})",
                step.hints.nudge
            );
            assert_ascii_safe(&format!("{sid}.hints.highlight"), &step.hints.highlight);
            assert_ascii_safe(&format!("{sid}.hints.explain"), &step.hints.explain);
            assert_ascii_safe(
                &format!("{sid}.hints.auto_demonstrate"),
                &step.hints.auto_demonstrate,
            );
        }
    }
}

#[test]
fn recovery_message_auto_demo_and_snapshot_json_are_ascii_safe_and_deterministic() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::TurnStructure)
        .expect("start lesson 1");

    let eval = session
        .submit_action("wrong_action")
        .expect("invalid action recovers cleanly");
    match eval {
        StepEvaluation::InvalidActionRecovered {
            recovery_message,
            escalated_hint,
            safe_undo_offer,
            ..
        } => {
            assert_ascii_safe("recovery_message", &recovery_message);
            assert!(
                recovery_message.starts_with("No worries - "),
                "recovery message must use ASCII dash separator (got {recovery_message:?})"
            );
            assert_ascii_safe("escalated_hint.message", &escalated_hint.message);
            let undo_json =
                serde_json::to_string_pretty(&safe_undo_offer).expect("serialize undo offer");
            assert_ascii_safe("safe_undo_offer.json", &undo_json);
        }
        other => panic!("expected InvalidActionRecovered, got {other:?}"),
    }

    let demo = session.auto_demonstrate_step().expect("auto demo");
    assert_ascii_safe(
        "auto_demo.demonstration_message",
        &demo.demonstration_message,
    );

    let snap_json = session.snapshot_json().expect("snapshot json");
    assert_ascii_safe("snapshot_json", &snap_json);

    let report_a = run_tutorial_campaign_coach_showcase();
    let report_b = run_tutorial_campaign_coach_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.lessons_completed, 5);
    assert_eq!(report_a.total_steps_completed, 20);
    assert!(report_a.hint_escalation_verified);
    assert!(report_a.undo_parity_verified);
    assert!(report_a.save_profile_verified);

    let json_a = run_tutorial_campaign_coach_showcase_json().expect("showcase json a");
    let json_b = run_tutorial_campaign_coach_showcase_json().expect("showcase json b");
    assert_eq!(json_a, json_b);
    assert_ascii_safe("showcase_json", &json_a);
}
