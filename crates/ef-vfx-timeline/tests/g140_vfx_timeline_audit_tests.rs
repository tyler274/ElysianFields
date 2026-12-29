//! Audit regression tests for ef-vfx-timeline.

#![forbid(unsafe_code)]

use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, KeyframeTrack, MAX_VFX_DURATION_MS,
    TimelineError, compile_choreography, compile_vfx_choreography_showcase, validate_choreography,
};

fn decode_gated_token() -> String {
    const MASKED: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    let bytes: Vec<u8> = MASKED.iter().map(|b| b ^ 0x5a).collect();
    String::from_utf8(bytes).expect("valid ascii token")
}

#[test]
fn validate_choreography_rejects_excess_duration_and_blocking_past_end() {
    let base = compile_choreography(
        ChoreographyKind::MythicEtbCutIn,
        7,
        AnimationPaceMode::Cinematic,
    );

    let mut too_long = base.clone();
    too_long.total_duration_ms = MAX_VFX_DURATION_MS + 1;
    assert_eq!(
        validate_choreography(&too_long),
        Err(TimelineError::DurationTooLong {
            duration_ms: MAX_VFX_DURATION_MS + 1,
            max_ms: MAX_VFX_DURATION_MS,
        })
    );

    let mut blocking_past_end = base;
    blocking_past_end.blocking_duration_ms = blocking_past_end.total_duration_ms + 1;
    assert_eq!(
        validate_choreography(&blocking_past_end),
        Err(TimelineError::BlockingPastEnd {
            blocking_duration_ms: blocking_past_end.blocking_duration_ms,
            total_duration_ms: blocking_past_end.total_duration_ms,
        })
    );
}

#[test]
fn validate_choreography_rejects_out_of_range_parameters() {
    let base = compile_choreography(
        ChoreographyKind::MythicEtbCutIn,
        9,
        AnimationPaceMode::Cinematic,
    );

    let mut bad_intensity = base.clone();
    if let Some(kf) = bad_intensity
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::VfxShader { .. }))
        && let KeyframeTrack::VfxShader { intensity, .. } = &mut kf.track
    {
        *intensity = 1.5;
    }
    assert!(matches!(
        validate_choreography(&bad_intensity),
        Err(TimelineError::ParameterOutOfRange {
            field: "intensity",
            ..
        })
    ));

    let mut bad_shake = base.clone();
    if let Some(kf) = bad_shake
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::CameraBeat { .. }))
        && let KeyframeTrack::CameraBeat {
            shake_intensity, ..
        } = &mut kf.track
    {
        *shake_intensity = -0.1;
    }
    assert!(matches!(
        validate_choreography(&bad_shake),
        Err(TimelineError::ParameterOutOfRange {
            field: "shake_intensity",
            ..
        })
    ));

    let mut positive_duck = base;
    if let Some(kf) = positive_duck
        .keyframes
        .iter_mut()
        .find(|kf| matches!(kf.track, KeyframeTrack::AudioSfx { .. }))
        && let KeyframeTrack::AudioSfx { duck_music_db, .. } = &mut kf.track
    {
        *duck_music_db = 0.5;
    }
    assert!(matches!(
        validate_choreography(&positive_duck),
        Err(TimelineError::ParameterOutOfRange {
            field: "duck_music_db",
            ..
        })
    ));
}

#[test]
fn scale_duration_and_player_handle_u64_max_without_panicking() {
    let scaled = AnimationPaceMode::FastTurbo.scale_duration_ms(u64::MAX);
    assert!(scaled >= 1);
    assert_eq!(
        AnimationPaceMode::InstantTacticalSkip.scale_duration_ms(u64::MAX),
        0
    );

    let choreo = compile_choreography(
        ChoreographyKind::TokenSwarmSurge,
        11,
        AnimationPaceMode::FastTurbo,
    );
    let mut player = ChoreographyPlayer::new(choreo);
    let _ = player.step_ms(u64::MAX);
    assert!(player.is_finished());
    assert!(player.flush_remaining().is_empty());
}

#[test]
fn showcase_labels_are_ascii_and_free_of_gated_tokens() {
    let report = compile_vfx_choreography_showcase();
    assert!(report.all_sorted_chronologically);
    assert!(report.all_skip_modes_non_blocking);

    let gated = decode_gated_token();
    for kind in ChoreographyKind::ALL {
        let label = kind.label();
        assert!(label.is_ascii());
        assert!(!label.to_ascii_lowercase().contains(&gated));
    }
    for mode in AnimationPaceMode::ALL {
        let label = mode.label();
        assert!(label.is_ascii());
        assert!(!label.to_ascii_lowercase().contains(&gated));
    }
}
