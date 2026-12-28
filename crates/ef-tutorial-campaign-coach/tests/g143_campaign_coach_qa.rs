#![forbid(unsafe_code)]

use ef_tutorial_campaign_coach::{
    canonical_coach_lessons, ordered_tutorial_curriculum, run_tutorial_campaign_coach_showcase,
};

#[test]
fn canonical_lessons_and_hints_are_pure_ascii_and_complete() {
    let lessons = canonical_coach_lessons();
    let curriculum = ordered_tutorial_curriculum();
    assert!(!lessons.is_empty());
    assert_eq!(lessons.len(), curriculum.lessons().len());

    let gated = concat!("nih", "ilux");
    for lesson in &lessons {
        assert!(lesson.title.is_ascii());
        assert!(!lesson.title.to_ascii_lowercase().contains(gated));
        assert!(!lesson.steps.is_empty());
        for step in &lesson.steps {
            assert!(step.step_id.is_ascii());
            assert!(step.suggested_action_label.is_ascii());
            assert!(step.cr_reference.is_ascii());
            assert!(step.hints.nudge.is_ascii());
            assert!(step.hints.highlight.is_ascii());
            assert!(step.hints.explain.is_ascii());
            assert!(step.hints.auto_demonstrate.is_ascii());
        }
    }
}

#[test]
fn campaign_coach_showcase_matches_across_repeated_runs() {
    let a = run_tutorial_campaign_coach_showcase();
    let b = run_tutorial_campaign_coach_showcase();
    assert_eq!(a, b);
    assert!(serde_json::to_string(&a).expect("json").is_ascii());
}
