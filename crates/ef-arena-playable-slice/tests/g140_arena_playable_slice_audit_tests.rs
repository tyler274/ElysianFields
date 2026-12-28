//! Focused audit regression tests for `ef-arena-playable-slice`.
//!
//! Covers the `MAX_PLAYABLE_FRAME_TOKENS` OOM cap, `match_index` overflow
//! safety, error-returning JSON showcase serialization, and pure-integer
//! slice turn/hand/life/action bounds.

#![forbid(unsafe_code)]

use ef_arena_playable_slice::{
    MAX_PLAYABLE_FRAME_TOKENS, MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS,
    MIN_SLICE_LIFE, PlayableArenaSliceReport, PlayableSliceError, SliceBoundsError,
    apply_life_delta_clamped_pure, build_playable_table_frame, clamp_hand_size_pure,
    clamp_life_total_pure, clamp_slice_turn_cap_pure, run_playable_arena_slice_showcase_json,
    validate_hand_size_pure, validate_legal_action_index_pure, validate_slice_turn_pure,
};
use ef_arena_table_ux::TacticalClarityMode;

#[test]
fn build_playable_table_frame_enforces_token_cap_and_handles_max_match_index() {
    assert!(matches!(
        build_playable_table_frame(1, 0, TacticalClarityMode::Cinematic3d),
        Err(PlayableSliceError::InvalidConfig(_))
    ));
    assert!(matches!(
        build_playable_table_frame(
            1,
            MAX_PLAYABLE_FRAME_TOKENS + 1,
            TacticalClarityMode::Cinematic3d
        ),
        Err(PlayableSliceError::InvalidConfig(_))
    ));
    assert!(matches!(
        build_playable_table_frame(1, u32::MAX, TacticalClarityMode::Cinematic3d),
        Err(PlayableSliceError::InvalidConfig(_))
    ));

    let frame = build_playable_table_frame(u32::MAX, 4, TacticalClarityMode::Cinematic3d)
        .expect("max match_index frame must not overflow");
    let total: u64 = frame.clusters.iter().map(|c| c.count).sum();
    assert_eq!(total, 4);
}

#[test]
fn showcase_json_serializes_without_expect_and_roundtrips() {
    let json = run_playable_arena_slice_showcase_json().expect("showcase json");
    let report: PlayableArenaSliceReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert!(report.all_checks_passed);
    assert_ne!(report.report_digest, 0);
}

#[test]
fn pure_slice_bounds_reject_zero_and_overflow_extremes() {
    assert_eq!(clamp_slice_turn_cap_pure(0), 1);
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);
    assert_eq!(
        validate_slice_turn_pure(0, 10),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 0, cap: 10 })
    );
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    );
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX, 3),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: usize::MAX,
            legal_count: 3,
        })
    );
    assert_eq!(clamp_life_total_pure(i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(clamp_life_total_pure(i32::MAX), MAX_SLICE_LIFE);
    assert_eq!(
        apply_life_delta_clamped_pure(i32::MIN, i32::MIN),
        MIN_SLICE_LIFE
    );
    assert_eq!(
        apply_life_delta_clamped_pure(i32::MAX, i32::MAX),
        MAX_SLICE_LIFE
    );
    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(
        validate_hand_size_pure(MAX_SLICE_HAND_SIZE + 1, usize::MAX),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: MAX_SLICE_HAND_SIZE + 1,
            cap: MAX_SLICE_HAND_SIZE,
        })
    );
}
