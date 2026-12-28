#![forbid(unsafe_code)]

use ef_arena_playable_slice::{
    MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE, SliceBoundsError,
    apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_life_total_pure,
    clamp_slice_turn_cap_pure, run_playable_arena_slice_showcase, validate_hand_size_pure,
    validate_legal_action_index_pure, validate_slice_turn_pure,
};

#[test]
fn slice_turn_action_life_and_hand_bounds_clamp_and_fail_closed() {
    assert_eq!(clamp_slice_turn_cap_pure(0), 1);
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);
    assert_eq!(
        validate_slice_turn_pure(0, 20),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 0, cap: 20 })
    );
    assert_eq!(
        validate_slice_turn_pure(21, 20),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 21, cap: 20 })
    );
    assert_eq!(validate_slice_turn_pure(20, 20), Ok(20));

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
    assert_eq!(
        apply_life_delta_clamped_pure(MAX_SLICE_LIFE, i32::MAX),
        MAX_SLICE_LIFE
    );
    assert_eq!(
        apply_life_delta_clamped_pure(MIN_SLICE_LIFE, i32::MIN),
        MIN_SLICE_LIFE
    );

    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(
        validate_hand_size_pure(8, 7),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: 8,
            cap: 7,
        })
    );
    assert_eq!(validate_hand_size_pure(7, 7), Ok(7));
}

#[test]
fn playable_arena_slice_showcase_is_deterministic_and_pure_ascii() {
    let a = run_playable_arena_slice_showcase().expect("showcase a");
    let b = run_playable_arena_slice_showcase().expect("showcase b");
    assert!(a.all_checks_passed);
    assert_eq!(a.report_digest, b.report_digest);
    assert!(serde_json::to_string(&a).expect("json").is_ascii());
}
