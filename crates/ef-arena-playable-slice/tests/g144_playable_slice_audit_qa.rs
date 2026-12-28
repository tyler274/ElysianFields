#![forbid(unsafe_code)]
//! Audit QA tests for `ef-arena-playable-slice` turn caps, legal-action
//! bounds, life/hand clamping, and deterministic showcase replay.

use ef_arena_playable_slice::{
    MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE, SliceBoundsError,
    apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_life_total_pure,
    clamp_slice_turn_cap_pure, run_playable_arena_slice_showcase, validate_hand_size_pure,
    validate_legal_action_index_pure, validate_slice_turn_pure,
};

#[test]
fn slice_turn_action_life_and_hand_guards_fail_closed_and_replay_matches() {
    assert_eq!(clamp_slice_turn_cap_pure(0), 1);
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);
    assert_eq!(
        validate_slice_turn_pure(0, 10),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 0, cap: 10 })
    );
    assert_eq!(validate_slice_turn_pure(10, 10), Ok(10));
    assert_eq!(
        validate_slice_turn_pure(11, 10),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 11, cap: 10 })
    );

    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    );
    assert_eq!(
        validate_legal_action_index_pure(3, 3),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: 3,
            legal_count: 3,
        })
    );
    assert_eq!(validate_legal_action_index_pure(2, 3), Ok(2));

    assert_eq!(clamp_life_total_pure(i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(clamp_life_total_pure(i32::MAX), MAX_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(20, i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(20, i32::MAX), MAX_SLICE_LIFE);

    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert!(matches!(
        validate_hand_size_pure(8, 7),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: 8,
            cap: 7,
        })
    ));

    let rep_a = run_playable_arena_slice_showcase().expect("showcase a");
    let rep_b = run_playable_arena_slice_showcase().expect("showcase b");
    assert_eq!(rep_a, rep_b);
}
