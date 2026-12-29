//! Integration tests for monotonic VFX keyframe ordering, duration capping,
//! active effect caps, and opacity/intensity basis-point clamping.

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS, VFX_BPS_SCALE,
    VfxTimelineBoundsError, acquire_vfx_slots_bounded_pure, clamp_active_vfx_cap_pure,
    clamp_intensity_bps_pure, compile_choreography, release_vfx_slots_bounded_pure,
    validate_compiled_choreography_timestamps, validate_keyframe_step_pure,
    validate_keyframe_timestamps_slice,
};

#[test]
fn validates_keyframe_monotonicity_duration_and_live_choreographies() {
    assert_eq!(
        validate_keyframe_step_pure(0, 100, MAX_VFX_DURATION_MS + 1),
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
        validate_keyframe_step_pure(500, 1_200, 1_000),
        Err(VfxTimelineBoundsError::KeyframePastDuration {
            t_ms: 1_200,
            duration_ms: 1_000,
        })
    );
    assert!(validate_keyframe_timestamps_slice(&[0, 100, 100, 500, 1_000], 1_000).is_ok());

    for &kind in &ChoreographyKind::ALL {
        for &mode in &AnimationPaceMode::ALL {
            let choreo = compile_choreography(kind, 42, mode);
            assert!(validate_compiled_choreography_timestamps(&choreo).is_ok());
        }
    }
}

#[test]
fn clamps_active_vfx_cap_slots_and_intensity_bps() {
    assert_eq!(clamp_intensity_bps_pure(0), 0);
    assert_eq!(clamp_intensity_bps_pure(6_500), 6_500);
    assert_eq!(clamp_intensity_bps_pure(25_000), VFX_BPS_SCALE);

    assert_eq!(clamp_active_vfx_cap_pure(0), 1);
    assert_eq!(clamp_active_vfx_cap_pure(32), 32);
    assert_eq!(clamp_active_vfx_cap_pure(500), MAX_ACTIVE_VFX);

    assert_eq!(acquire_vfx_slots_bounded_pure(28, 10, 32), (32, 4, 6));
    assert_eq!(acquire_vfx_slots_bounded_pure(10, 5, 32), (15, 5, 0));
    assert_eq!(release_vfx_slots_bounded_pure(5, 8), (0, 5));
}
