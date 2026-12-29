//! G144 audit QA tests for `ef-vfx-timeline` covering reduced-motion /
//! skip-mode zero-blocking bounds, non-finite parameter rejection, and
//! deterministic playback across all choreography kinds.

#![forbid(unsafe_code)]

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, KeyframeTrack, TimelineError,
    acquire_vfx_slots_bounded_pure, clamp_intensity_bps_pure, compile_choreography,
    compile_vfx_choreography_showcase, release_vfx_slots_bounded_pure, validate_choreography,
};

#[test]
fn showcase_determinism_and_skip_mode_zero_blocking_guarantees() {
    let a = compile_vfx_choreography_showcase();
    let b = compile_vfx_choreography_showcase();
    assert_eq!(a, b);
    assert!(a.all_sorted_chronologically);
    assert!(a.all_skip_modes_non_blocking);

    for &kind in &ChoreographyKind::ALL {
        let skip = compile_choreography(kind, 99, AnimationPaceMode::InstantTacticalSkip);
        assert_eq!(skip.total_duration_ms, 0);
        assert_eq!(skip.blocking_duration_ms, 0);
        for kf in &skip.keyframes {
            if let KeyframeTrack::VfxShader { intensity, .. } = kf.track {
                assert_eq!(intensity, 0.0);
            }
            if let KeyframeTrack::CameraBeat {
                shake_intensity, ..
            } = kf.track
            {
                assert_eq!(shake_intensity, 0.0);
            }
        }

        let mut player = ChoreographyPlayer::new(skip);
        let emitted = player.step_ms(0);
        assert!(!emitted.is_empty());
        assert!(player.is_finished());
        assert!(player.step_ms(100).is_empty());
    }
}

#[test]
fn validator_rejects_non_finite_and_out_of_range_parameters_and_conserves_slots() {
    let base = compile_choreography(
        ChoreographyKind::BossPhaseTwoTransition,
        7,
        AnimationPaceMode::Cinematic,
    );

    let mut bad_intensity = base.clone();
    if let Some(kf) = bad_intensity
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::VfxShader { .. }))
        && let KeyframeTrack::VfxShader { intensity, .. } = &mut kf.track
    {
        *intensity = f32::INFINITY;
    }
    assert!(matches!(
        validate_choreography(&bad_intensity),
        Err(TimelineError::NonFiniteParameter {
            field: "intensity",
            ..
        })
    ));

    let mut bad_duck = base;
    if let Some(kf) = bad_duck
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::AudioSfx { .. }))
        && let KeyframeTrack::AudioSfx { duck_music_db, .. } = &mut kf.track
    {
        *duck_music_db = 3.0;
    }
    assert!(matches!(
        validate_choreography(&bad_duck),
        Err(TimelineError::ParameterOutOfRange {
            field: "duck_music_db",
            ..
        })
    ));

    assert_eq!(clamp_intensity_bps_pure(50_000), 10_000);
    let (active, granted, rejected) = acquire_vfx_slots_bounded_pure(u32::MAX, 5, 128);
    assert_eq!(active, u32::MAX);
    assert_eq!(granted, 0);
    assert_eq!(rejected, 5);
    let (after, released) = release_vfx_slots_bounded_pure(4, 10);
    assert_eq!(after, 0);
    assert_eq!(released, 4);
}
