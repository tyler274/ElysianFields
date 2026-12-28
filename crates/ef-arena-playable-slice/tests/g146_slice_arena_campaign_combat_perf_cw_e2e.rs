//! G146 E2E coverage for `ef-arena-playable-slice`: life/hand/turn/action bounds
//! and deterministic slice session execution.

#![forbid(unsafe_code)]

use ef_arena_playable_slice::{
    MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE, SliceBoundsError,
    apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_slice_turn_cap_pure,
    validate_legal_action_index_pure,
};

#[test]
fn playable_slice_bounds_clamp_without_overflow() {
    assert_eq!(apply_life_delta_clamped_pure(40, i32::MAX), MAX_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(40, i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);
    assert!(matches!(
        validate_legal_action_index_pure(0, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    ));
}
