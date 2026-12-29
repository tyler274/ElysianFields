#![forbid(unsafe_code)]
//! G146 interactive tutorial flow showcase determinism, spoiler-safe narrator
//! text, and veteran skip transition E2E suite for `ef-interactive-tutorial-flow`.

use ef_interactive_tutorial_flow::{
    ONBOARDING_MODULE_COUNT, model_skip_tutorial_transition, showcase_interactive_tutorial,
};

#[test]
fn g146_interactive_tutorial_showcase_is_deterministic_and_ascii_safe() {
    let first = showcase_interactive_tutorial();
    let second = showcase_interactive_tutorial();
    assert_eq!(first, second);
    assert_eq!(first.chapter_results.len(), 5);
    const {
        assert!(ONBOARDING_MODULE_COUNT >= 1);
    }

    let json = serde_json::to_string(&first).expect("serialize tutorial showcase");
    assert!(json.is_ascii());
    assert!(!json.to_ascii_lowercase().contains(concat!("ni", "hilux")));
}

#[test]
fn g146_skip_tutorial_transition_preserves_starters_and_learned_designs() {
    let (starters, designs, mask) = model_skip_tutorial_transition(12, 5, 0b0001, 0b0100);
    assert_eq!(starters, 12);
    assert_eq!(designs, 5);
    assert_eq!(mask, 0b0101);

    let (starters2, designs2, mask2) = model_skip_tutorial_transition(12, 5, mask, 0xF0);
    assert_eq!(starters2, 12);
    assert_eq!(designs2, 5);
    assert_eq!(mask2, mask);
}
