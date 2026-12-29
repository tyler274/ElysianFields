#![forbid(unsafe_code)]

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS, VFX_BPS_SCALE,
    VfxTimelineBoundsError, acquire_vfx_slots_bounded_pure, clamp_active_vfx_cap_pure,
    clamp_intensity_bps_pure, compile_choreography, release_vfx_slots_bounded_pure,
    validate_choreography, validate_compiled_choreography_timestamps, validate_keyframe_step_pure,
};

#[test]
fn compiled_choreographies_satisfy_keyframe_duration_and_pace_bounds() {
    for &kind in &ChoreographyKind::ALL {
        let cinematic = compile_choreography(kind, 11, AnimationPaceMode::Cinematic);
        let turbo = compile_choreography(kind, 11, AnimationPaceMode::FastTurbo);
        let skip = compile_choreography(kind, 11, AnimationPaceMode::InstantTacticalSkip);

        assert!(validate_choreography(&cinematic).is_ok());
        assert!(validate_choreography(&turbo).is_ok());
        assert!(validate_choreography(&skip).is_ok());
        assert!(validate_compiled_choreography_timestamps(&cinematic).is_ok());
        assert!(validate_compiled_choreography_timestamps(&turbo).is_ok());
        assert!(validate_compiled_choreography_timestamps(&skip).is_ok());

        assert_eq!(skip.total_duration_ms, 0);
        assert!(turbo.total_duration_ms <= cinematic.total_duration_ms);
        assert!(cinematic.total_duration_ms <= MAX_VFX_DURATION_MS);
    }
}

#[test]
fn vfx_bounds_reject_regression_past_duration_and_conserve_slots() {
    assert_eq!(
        validate_keyframe_step_pure(0, 0, MAX_VFX_DURATION_MS + 1),
        Err(VfxTimelineBoundsError::DurationTooLong {
            duration_ms: MAX_VFX_DURATION_MS + 1,
            max_ms: MAX_VFX_DURATION_MS,
        })
    );
    assert_eq!(
        validate_keyframe_step_pure(500, 499, 1_000),
        Err(VfxTimelineBoundsError::OutOfOrderKeyframe {
            prev_ms: 500,
            next_ms: 499,
        })
    );
    assert_eq!(
        validate_keyframe_step_pure(500, 1_001, 1_000),
        Err(VfxTimelineBoundsError::KeyframePastDuration {
            t_ms: 1_001,
            duration_ms: 1_000,
        })
    );
    assert!(validate_keyframe_step_pure(500, 1_000, 1_000).is_ok());

    assert_eq!(clamp_intensity_bps_pure(u16::MAX), VFX_BPS_SCALE);
    assert_eq!(clamp_active_vfx_cap_pure(0), 1);
    assert_eq!(clamp_active_vfx_cap_pure(u32::MAX), MAX_ACTIVE_VFX);

    let (next_active, granted, rejected) = acquire_vfx_slots_bounded_pure(30, 10, 32);
    assert_eq!(next_active, 32);
    assert_eq!(granted, 2);
    assert_eq!(rejected, 8);

    let (after_release, released) = release_vfx_slots_bounded_pure(next_active, 100);
    assert_eq!(after_release, 0);
    assert_eq!(released, 32);
}
