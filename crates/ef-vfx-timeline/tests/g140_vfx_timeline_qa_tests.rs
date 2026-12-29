//! Integration QA tests for VFX timeline keyframe monotonicity, duration clamping,
//! active-effect slot conservation, instant 0 ms skip accessibility, and digest integrity.

#![forbid(unsafe_code)]

use ef_vfx_summon::SummonPhase;
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, CompiledChoreography,
    DEFAULT_MAX_ACTIVE_VFX, KeyframeTrack, MAX_ACTIVE_VFX, MAX_VFX_DURATION_MS, TimelineError,
    VFX_BPS_SCALE, VfxTimelineBoundsError, acquire_vfx_slots_bounded_pure,
    clamp_active_vfx_cap_pure, clamp_intensity_bps_pure, compile_choreography,
    compile_vfx_choreography_showcase, release_vfx_slots_bounded_pure, validate_choreography,
    validate_compiled_choreography_timestamps, validate_keyframe_step_pure,
    validate_keyframe_timestamps_slice,
};

#[test]
fn all_compiled_timelines_enforce_keyframe_monotonicity_and_bounds() {
    for &kind in &ChoreographyKind::ALL {
        for &mode in &AnimationPaceMode::ALL {
            let choreo = compile_choreography(kind, 1_024, mode);
            validate_choreography(&choreo).expect("choreography valid");
            validate_compiled_choreography_timestamps(&choreo).expect("timestamps valid");
            assert!(choreo.total_duration_ms <= MAX_VFX_DURATION_MS);

            let mut prev_ms = 0u64;
            for kf in &choreo.keyframes {
                assert!(kf.time_ms >= prev_ms);
                assert!(kf.time_ms <= choreo.total_duration_ms);
                prev_ms = kf.time_ms;
                assert!(kf.label.is_ascii() && !kf.label.is_empty());

                match &kf.track {
                    KeyframeTrack::VfxShader { intensity, .. } => {
                        assert!(intensity.is_finite() && (0.0..=1.0).contains(intensity));
                    }
                    KeyframeTrack::CameraBeat {
                        shake_intensity, ..
                    } => {
                        assert!(
                            shake_intensity.is_finite() && (0.0..=1.0).contains(shake_intensity)
                        );
                    }
                    KeyframeTrack::AudioSfx { duck_music_db, .. }
                    | KeyframeTrack::VoiceLineCue { duck_music_db, .. } => {
                        assert!(duck_music_db.is_finite() && *duck_music_db <= 0.0);
                    }
                    KeyframeTrack::RigClip { rig_clip_name, .. } => {
                        assert!(rig_clip_name.is_ascii() && !rig_clip_name.is_empty());
                    }
                }
            }
        }
    }

    // Fail-closed pure bounds validation.
    assert!(validate_keyframe_timestamps_slice(&[0, 100, 100, 500], 500).is_ok());
    assert_eq!(
        validate_keyframe_step_pure(0, 0, MAX_VFX_DURATION_MS + 1),
        Err(VfxTimelineBoundsError::DurationTooLong {
            duration_ms: MAX_VFX_DURATION_MS + 1,
            max_ms: MAX_VFX_DURATION_MS,
        })
    );
    assert_eq!(
        validate_keyframe_step_pure(250, 249, 1_000),
        Err(VfxTimelineBoundsError::OutOfOrderKeyframe {
            prev_ms: 250,
            next_ms: 249,
        })
    );
    assert_eq!(
        validate_keyframe_step_pure(0, 1_001, 1_000),
        Err(VfxTimelineBoundsError::KeyframePastDuration {
            t_ms: 1_001,
            duration_ms: 1_000,
        })
    );
}

#[test]
fn duration_clamping_active_cap_and_intensity_bps_invariants() {
    assert_eq!(AnimationPaceMode::FastTurbo.scale_duration_ms(0), 0);
    assert_eq!(AnimationPaceMode::FastTurbo.scale_duration_ms(1), 1);
    assert_eq!(
        AnimationPaceMode::InstantTacticalSkip.scale_duration_ms(9_999),
        0
    );

    for &kind in &ChoreographyKind::ALL {
        let cinematic = compile_choreography(kind, 55, AnimationPaceMode::Cinematic);
        let turbo = compile_choreography(kind, 55, AnimationPaceMode::FastTurbo);
        assert!(turbo.total_duration_ms >= 1);
        assert!(turbo.total_duration_ms < cinematic.total_duration_ms);
        assert_eq!(turbo.blocking_duration_ms, turbo.total_duration_ms);
        assert_eq!(turbo.keyframes.len(), cinematic.keyframes.len());
    }

    // Active VFX cap and opacity/intensity basis-point clamping.
    assert_eq!(clamp_active_vfx_cap_pure(0), 1);
    assert_eq!(
        clamp_active_vfx_cap_pure(DEFAULT_MAX_ACTIVE_VFX),
        DEFAULT_MAX_ACTIVE_VFX
    );
    assert_eq!(
        clamp_active_vfx_cap_pure(MAX_ACTIVE_VFX + 99),
        MAX_ACTIVE_VFX
    );
    assert_eq!(clamp_intensity_bps_pure(0), 0);
    assert_eq!(clamp_intensity_bps_pure(5_000), 5_000);
    assert_eq!(clamp_intensity_bps_pure(u16::MAX), VFX_BPS_SCALE);

    // Slot acquisition and release conserve counts without overflow/underflow.
    let cap = clamp_active_vfx_cap_pure(DEFAULT_MAX_ACTIVE_VFX);
    let (next1, g1, r1) = acquire_vfx_slots_bounded_pure(0, 20, cap);
    assert_eq!((next1, g1, r1), (20, 20, 0));
    let (next2, g2, r2) = acquire_vfx_slots_bounded_pure(next1, 20, cap);
    assert_eq!((next2, g2, r2), (cap, cap - 20, 20 - (cap - 20)));
    assert_eq!(g2 + r2, 20);
    assert!(next2 <= cap);

    let (after_rel, rel) = release_vfx_slots_bounded_pure(next2, u32::MAX);
    assert_eq!((after_rel, rel), (0, cap));
}

#[test]
fn instant_zero_ms_skip_accessibility_and_flush_parity() {
    for &kind in &ChoreographyKind::ALL {
        let skip = compile_choreography(kind, 707, AnimationPaceMode::InstantTacticalSkip);
        assert_eq!(skip.total_duration_ms, 0);
        assert_eq!(skip.blocking_duration_ms, 0);
        assert!(!skip.pace_mode.is_blocking());
        assert!(skip.keyframes.iter().all(|kf| kf.time_ms == 0));

        assert!(skip.keyframes.iter().any(|kf| matches!(
            kf.track,
            KeyframeTrack::AudioSfx { cue, .. } if cue == kind.compact_skip_sfx()
        )));
        assert!(skip.keyframes.iter().any(|kf| matches!(
            kf.track,
            KeyframeTrack::VfxShader {
                phase: SummonPhase::Completed,
                ..
            }
        )));
        assert!(skip.keyframes.iter().any(|kf| matches!(
            kf.track,
            KeyframeTrack::RigClip { clip, .. } if clip == kind.final_rig_clip()
        )));

        let expected_len = skip.keyframes.len();
        let mut player = ChoreographyPlayer::new(skip);
        assert!(!player.is_finished());
        let batch = player.step_ms(0);
        assert_eq!(batch.len(), expected_len);
        assert!(player.is_finished());
        assert_eq!(player.remaining_count(), 0);
        assert!((player.progress() - 1.0).abs() < f32::EPSILON);
    }

    // Mid-flight flush emits remaining keyframes exactly once in order.
    let cine = compile_choreography(
        ChoreographyKind::BossPhaseTwoTransition,
        808,
        AnimationPaceMode::Cinematic,
    );
    let expected = cine.keyframes.clone();
    let mut player = ChoreographyPlayer::new(cine);
    let head = player.step_ms(1_000);
    assert!(!head.is_empty());
    assert!(!player.is_finished());
    let tail = player.flush_remaining();
    assert!(player.is_finished());
    let combined: Vec<_> = head.into_iter().chain(tail).collect();
    assert_eq!(combined, expected);
}

#[test]
fn deterministic_timeline_digest_and_tamper_rejection() {
    let r1 = compile_vfx_choreography_showcase();
    let r2 = compile_vfx_choreography_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.total_entries, 15);
    assert!(r1.all_sorted_chronologically);
    assert!(r1.all_skip_modes_non_blocking);

    for &kind in &ChoreographyKind::ALL {
        for &mode in &AnimationPaceMode::ALL {
            let a = compile_choreography(kind, 9_001, mode);
            let b = compile_choreography(kind, 9_001, mode);
            assert_eq!(a.digest, b.digest);
            let json = serde_json::to_string(&a).expect("serialize");
            let restored: CompiledChoreography = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(restored, a);
            assert!(validate_choreography(&restored).is_ok());
        }
    }

    let base = compile_choreography(
        ChoreographyKind::MythicEtbCutIn,
        42,
        AnimationPaceMode::Cinematic,
    );
    assert_ne!(
        base.digest,
        compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            43,
            AnimationPaceMode::Cinematic
        )
        .digest
    );
    assert_ne!(
        base.digest,
        compile_choreography(
            ChoreographyKind::MythicEtbCutIn,
            42,
            AnimationPaceMode::FastTurbo
        )
        .digest
    );

    // Tampered digest, out-of-order timestamp, past-end timestamp, and Inf duck fail closed.
    let mut bad_digest = base.clone();
    bad_digest.digest ^= 0x1;
    assert!(matches!(
        validate_choreography(&bad_digest),
        Err(TimelineError::DigestMismatch { .. })
    ));

    let mut past_end = base.clone();
    past_end.keyframes[0].time_ms = past_end.total_duration_ms + 1;
    assert!(matches!(
        validate_choreography(&past_end),
        Err(TimelineError::TimestampPastEnd { .. })
    ));

    let mut bad_skip = compile_choreography(
        ChoreographyKind::TokenSwarmSurge,
        42,
        AnimationPaceMode::InstantTacticalSkip,
    );
    bad_skip.blocking_duration_ms = 1;
    assert!(matches!(
        validate_choreography(&bad_skip),
        Err(TimelineError::SkipModeBlocks(1))
    ));

    let mut inf_duck = base;
    if let Some(kf) = inf_duck
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::AudioSfx { .. }))
        && let KeyframeTrack::AudioSfx { duck_music_db, .. } = &mut kf.track
    {
        *duck_music_db = f32::NEG_INFINITY;
    }
    assert!(matches!(
        validate_choreography(&inf_duck),
        Err(TimelineError::NonFiniteParameter {
            field: "duck_music_db",
            ..
        })
    ));
}
