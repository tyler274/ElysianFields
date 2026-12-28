#![forbid(unsafe_code)]
//! G146 guidance tier transitions, pure-ASCII prompt metadata, and highlight
//! target safety E2E suite for `ef-mtg-tutorial`.

use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn g146_guidance_levels_step_monotonically_and_stay_ascii_clean() {
    assert_eq!(GuidanceLevel::ALL.len(), 4);
    for level in GuidanceLevel::ALL {
        assert!(level.label().is_ascii());
        assert!(level.description().is_ascii());
        assert!(
            !level
                .description()
                .to_ascii_lowercase()
                .contains(concat!("ni", "hilux"))
        );
    }

    assert_eq!(
        GuidanceLevel::HandHeld.recommend_step_down(5, 3),
        Some(GuidanceLevel::ContextualHints)
    );
    assert_eq!(GuidanceLevel::HandHeld.recommend_step_down(2, 3), None);
    assert_eq!(GuidanceLevel::HandHeld.recommend_step_down(10, 0), None);
    assert_eq!(
        GuidanceLevel::Experienced.step_up(),
        Some(GuidanceLevel::CoachOnDemand)
    );
    assert_eq!(GuidanceLevel::Experienced.step_down(), None);
}
