#![forbid(unsafe_code)]

//! G141 QA verifying VFX timeline duration/playback bounds, active-VFX slot
//! accounting, InstantTacticalSkip 0ms parity, and choreography determinism.

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS,
    TimelineError, VFX_BPS_SCALE, VfxTimelineBoundsError, acquire_vfx_slots_bounded_pure,
    clamp_active_vfx_cap_pure, clamp_intensity_bps_pure, compile_choreography,
    release_vfx_slots_bounded_pure, validate_choreography, validate_keyframe_step_pure,
    validate_keyframe_timestamps_slice,
};

#[test]
fn all_kinds_and_pace_modes_are_deterministic_and_bounded() {
    for &kind in &ChoreographyKind::ALL {
        for &mode in &AnimationPaceMode::ALL {
            let a = compile_choreography(kind, 9001, mode);
            let b = compile_choreography(kind, 9001, mode);
            assert_eq!(a, b);
            assert_eq!(a.digest, b.digest);
            assert!(a.total_duration_ms <= MAX_VFX_DURATION_MS);
            assert!(a.blocking_duration_ms <= a.total_duration_ms);
            assert!(validate_choreography(&a).is_ok());

            if mode == AnimationPaceMode::InstantTacticalSkip {
                assert_eq!(a.blocking_duration_ms, 0);
                assert_eq!(a.total_duration_ms, 0);
                let mut player = ChoreographyPlayer::new(a);
                let emitted = player.step_ms(0);
                assert!(!emitted.is_empty());
                assert!(player.is_finished());
            }
        }
    }
}

#[test]
fn duration_keyframe_and_active_vfx_slot_bounds_fail_closed() {
    let mut over_dur = compile_choreography(
        ChoreographyKind::CommanderSummon,
        7,
        AnimationPaceMode::Cinematic,
    );
    over_dur.total_duration_ms = MAX_VFX_DURATION_MS + 1;
    assert!(matches!(
        validate_choreography(&over_dur),
        Err(TimelineError::DurationTooLong { .. })
    ));

    assert_eq!(
        validate_keyframe_step_pure(100, 99, 500),
        Err(VfxTimelineBoundsError::OutOfOrderKeyframe {
            prev_ms: 100,
            next_ms: 99,
        })
    );
    assert_eq!(
        validate_keyframe_step_pure(100, 501, 500),
        Err(VfxTimelineBoundsError::KeyframePastDuration {
            t_ms: 501,
            duration_ms: 500,
        })
    );
    assert_eq!(
        validate_keyframe_timestamps_slice(&[0, 100, 100, 500], 500),
        Ok(())
    );
    assert_eq!(clamp_intensity_bps_pure(u16::MAX), VFX_BPS_SCALE);
    assert_eq!(clamp_active_vfx_cap_pure(u32::MAX), MAX_ACTIVE_VFX);

    assert_eq!(acquire_vfx_slots_bounded_pure(2, 2, 4), (4, 2, 0));
    assert_eq!(acquire_vfx_slots_bounded_pure(3, 5, 4), (4, 1, 4));
    assert_eq!(release_vfx_slots_bounded_pure(3, 2), (1, 2));
    assert_eq!(release_vfx_slots_bounded_pure(1, 5), (0, 1));
}
