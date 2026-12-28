//! Integration tests for playable-slice turn cap clamping, legal-action index
//! bounds, and life-total / hand-size sanity clamping.

use ef_arena_playable_slice::{
    DEFAULT_SLICE_STARTING_LIFE, DEFAULT_SLICE_TURN_CAP, MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE,
    MAX_SLICE_TURNS, MIN_SLICE_LIFE, SLICE_BOUNDS_KANI_HARNESS_COUNT, SLICE_DEFAULT_HAND_LIMIT,
    SliceBoundsError, apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_life_total_pure,
    clamp_slice_turn_cap_pure, validate_hand_size_pure, validate_legal_action_index_pure,
    validate_slice_turn_pure,
};

#[test]
fn turn_caps_and_legal_action_indices_fail_closed() {
    assert_eq!(SLICE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_slice_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_slice_turn_cap_pure(DEFAULT_SLICE_TURN_CAP),
        DEFAULT_SLICE_TURN_CAP
    );
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);

    assert_eq!(
        validate_slice_turn_pure(0, DEFAULT_SLICE_TURN_CAP),
        Err(SliceBoundsError::TurnOutOfBounds {
            turn: 0,
            cap: DEFAULT_SLICE_TURN_CAP,
        })
    );
    assert_eq!(validate_slice_turn_pure(1, DEFAULT_SLICE_TURN_CAP), Ok(1));
    assert_eq!(
        validate_slice_turn_pure(DEFAULT_SLICE_TURN_CAP + 1, DEFAULT_SLICE_TURN_CAP),
        Err(SliceBoundsError::TurnOutOfBounds {
            turn: DEFAULT_SLICE_TURN_CAP + 1,
            cap: DEFAULT_SLICE_TURN_CAP,
        })
    );

    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    );
    assert_eq!(validate_legal_action_index_pure(2, 3), Ok(2));
    assert_eq!(
        validate_legal_action_index_pure(3, 3),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: 3,
            legal_count: 3,
        })
    );
}

#[test]
fn life_totals_and_hand_sizes_clamp_idempotently() {
    assert_eq!(clamp_life_total_pure(i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(
        clamp_life_total_pure(DEFAULT_SLICE_STARTING_LIFE),
        DEFAULT_SLICE_STARTING_LIFE
    );
    assert_eq!(clamp_life_total_pure(i32::MAX), MAX_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(i32::MAX, 100), MAX_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(i32::MIN, -10), MIN_SLICE_LIFE);
    assert_eq!(
        apply_life_delta_clamped_pure(DEFAULT_SLICE_STARTING_LIFE, -3),
        17
    );

    assert_eq!(clamp_hand_size_pure(0), 0);
    assert_eq!(
        clamp_hand_size_pure(SLICE_DEFAULT_HAND_LIMIT),
        SLICE_DEFAULT_HAND_LIMIT
    );
    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(validate_hand_size_pure(7, 7), Ok(7));
    assert_eq!(
        validate_hand_size_pure(8, 7),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: 8,
            cap: 7,
        })
    );
}
