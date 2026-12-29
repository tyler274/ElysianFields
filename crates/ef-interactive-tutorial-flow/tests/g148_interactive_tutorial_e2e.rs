//! G148.34 E2E tests for `ef-interactive-tutorial-flow`: step progression,
//! skip/reset invariants, vault-safety guarantees, and deterministic showcase.

#![forbid(unsafe_code)]

use ef_interactive_tutorial_flow::{
    ONBOARDING_MODULE_COUNT, TOTAL_ONBOARDING_STEPS, default_onboarding_modules,
    latch_completed_step, model_skip_tutorial_transition, ordered_chapter_specs,
    showcase_interactive_tutorial,
};

#[test]
fn interactive_tutorial_chapters_onboarding_and_skip_invariants_hold() {
    let chapters = ordered_chapter_specs();
    assert_eq!(chapters.len(), 5);
    for ch in &chapters {
        assert!(!ch.completion_message.headline.trim().is_empty());
        assert!(!ch.steps.is_empty());
    }

    let modules = default_onboarding_modules();
    assert_eq!(modules.len(), ONBOARDING_MODULE_COUNT);
    let total_steps: usize = modules.iter().map(|m| m.steps.len()).sum();
    assert_eq!(total_steps, TOTAL_ONBOARDING_STEPS);

    let mut mask = 0u16;
    for idx in 0..TOTAL_ONBOARDING_STEPS {
        let next = latch_completed_step(mask, idx);
        assert_eq!(next & mask, mask, "completed bits must be monotonic");
        mask = next;
    }
    assert_eq!(latch_completed_step(mask, TOTAL_ONBOARDING_STEPS + 5), mask);

    let (starters, designs, skipped) = model_skip_tutorial_transition(6, 12, 0b0010, 0b1101);
    assert_eq!(starters, 6, "skipping must never reduce starter decks");
    assert_eq!(designs, 12, "skipping must never reduce learned designs");
    assert_eq!(skipped, 0b1111);

    let s1 = showcase_interactive_tutorial();
    let s2 = showcase_interactive_tutorial();
    assert_eq!(s1.chapter_results.len(), 5);
    assert!(s1.mistake_undo_verified);
    assert_eq!(s1.digest, s2.digest);
}
