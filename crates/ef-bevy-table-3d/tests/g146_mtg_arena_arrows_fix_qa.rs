#![forbid(unsafe_code)]

use ef_bevy_table_3d::{SPELL_STACK_ANCHOR, SPELL_STACK_STEP_HEIGHT};

#[test]
fn spell_stack_anchor_constants_are_finite_and_positive() {
    assert!(SPELL_STACK_ANCHOR.iter().all(|c| c.is_finite()));
    assert!(SPELL_STACK_STEP_HEIGHT.is_finite() && SPELL_STACK_STEP_HEIGHT > 0.0);
}

#[cfg(feature = "3d-pbr")]
#[test]
fn mtg_arena_targeting_arc_colors_match_semantic_palette() {
    use ef_bevy_table_3d::{TargetingArcKind, targeting_arc_colors};

    assert_eq!(
        targeting_arc_colors(TargetingArcKind::Attack),
        ([0.96, 0.20, 0.16], [1.0, 0.48, 0.14])
    );
    assert_eq!(
        targeting_arc_colors(TargetingArcKind::Block),
        ([0.98, 0.56, 0.12], [1.0, 0.78, 0.22])
    );
    assert_eq!(
        targeting_arc_colors(TargetingArcKind::Target),
        ([0.18, 0.62, 1.0], [0.24, 0.92, 1.0])
    );
    assert_eq!(
        targeting_arc_colors(TargetingArcKind::Spell),
        ([0.20, 0.74, 1.0], [0.52, 0.95, 1.0])
    );
}
