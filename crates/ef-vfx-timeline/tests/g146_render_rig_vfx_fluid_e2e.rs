#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-vfx-timeline`:
//! duration/keyframe/active-cap overflow bounds at `u64::MAX`/`u32::MAX`,
//! deterministic compilation across all choreography kinds and pace modes,
//! and instant tactical skip `0 ms` non-blocking guarantee.

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS,
    VFX_BPS_SCALE, acquire_vfx_slots_bounded_pure, clamp_active_vfx_cap_pure,
    clamp_intensity_bps_pure, compile_choreography, release_vfx_slots_bounded_pure,
    validate_choreography, validate_compiled_choreography_timestamps, validate_keyframe_step_pure,
};

#[test]
fn timeline_duration_cap_and_slot_guards_reject_u64_max() {
    assert_eq!(clamp_intensity_bps_pure(u16::MAX), VFX_BPS_SCALE);
    assert_eq!(clamp_active_vfx_cap_pure(0), 1);
    assert_eq!(clamp_active_vfx_cap_pure(u32::MAX), MAX_ACTIVE_VFX);

    let (next, granted, rejected) = acquire_vfx_slots_bounded_pure(100, u32::MAX, MAX_ACTIVE_VFX);
    assert_eq!(next, MAX_ACTIVE_VFX);
    assert_eq!(granted + rejected, u32::MAX);
    let (after, released) = release_vfx_slots_bounded_pure(next, u32::MAX);
    assert_eq!(after, 0);
    assert_eq!(released, MAX_ACTIVE_VFX);

    assert!(validate_keyframe_step_pure(0, 0, u64::MAX).is_err());
    assert!(validate_keyframe_step_pure(100, 99, MAX_VFX_DURATION_MS).is_err());
    assert!(validate_keyframe_step_pure(0, MAX_VFX_DURATION_MS + 1, MAX_VFX_DURATION_MS).is_err());
}

#[test]
fn all_choreographies_validate_deterministically_and_skip_mode_is_zero_ms() {
    for kind in ChoreographyKind::ALL {
        for pace in AnimationPaceMode::ALL {
            let a = compile_choreography(kind, 42, pace);
            let b = compile_choreography(kind, 42, pace);
            assert_eq!(a, b);
            validate_choreography(&a).expect("valid choreography");
            validate_compiled_choreography_timestamps(&a).expect("valid timestamps");
            if pace == AnimationPaceMode::InstantTacticalSkip {
                assert_eq!(a.total_duration_ms, 0);
                assert_eq!(a.blocking_duration_ms, 0);
            }
            let mut player = ChoreographyPlayer::new(a);
            let flushed = player.flush_remaining();
            assert!(!flushed.is_empty());
            assert!(player.is_finished());
            assert!((player.progress() - 1.0).abs() < 1.0e-6);
        }
    }
}
