#![forbid(unsafe_code)]

use ef_audio_director::MusicState;
use ef_stage3d_core::VrmExpressionPose;
use ef_stage3d_theater_player::{
    CameraShotKind, PlaybackSpeedMode, TheaterCueFrame, TheaterPlayerError, VisemeHint,
    validate_cue_timeline,
};
use ef_voice_cast_bridge::VoiceResolutionMode;

fn sample_frame(frame_ms: u64, duration_ms: u64, end_ms: u64) -> TheaterCueFrame {
    TheaterCueFrame {
        frame_ms,
        duration_ms,
        end_ms,
        act_id: "book-01-act-01".to_owned(),
        audio_cue_id: format!("cue-{frame_ms}"),
        scene_id: "sc-01".to_owned(),
        speaker: "narrator".to_owned(),
        speaker_display_name: "Narrator".to_owned(),
        resolved_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
        voice_resolution_mode: VoiceResolutionMode::NativeNarrator,
        fallback_applied: true,
        viseme_hint: VisemeHint {
            channel: "neutral".to_owned(),
            weight: 0.0,
            pose: VrmExpressionPose::default(),
        },
        subtitle_text: "Clear cue.".to_owned(),
        non_verbal_caption: None,
        music_state: MusicState::ExplorationAmbient,
        music_track_id: "ost.hss.exploration".to_owned(),
        music_gain_db: -6.0,
        camera_shot: CameraShotKind::EstablishingWide,
        vfx_choreography: None,
        spoiler_safe: true,
    }
}

#[test]
fn g144_validate_cue_timeline_enforces_exact_end_ms_consistency() {
    let valid = vec![sample_frame(0, 250, 250), sample_frame(250, 150, 400)];
    assert!(validate_cue_timeline("book-01-act-01", &valid, PlaybackSpeedMode::Normal1x).is_ok());

    // End too short (still >= frame_ms) must fail closed.
    let short_end = vec![sample_frame(100, 250, 200)];
    assert!(matches!(
        validate_cue_timeline("book-01-act-01", &short_end, PlaybackSpeedMode::Normal1x),
        Err(TheaterPlayerError::TimelineNotMonotonic {
            prev_ms: 350,
            curr_ms: 200,
            ..
        })
    ));

    // End too long must fail closed.
    let long_end = vec![sample_frame(100, 250, 999)];
    assert!(matches!(
        validate_cue_timeline("book-01-act-01", &long_end, PlaybackSpeedMode::Normal1x),
        Err(TheaterPlayerError::TimelineNotMonotonic {
            prev_ms: 350,
            curr_ms: 999,
            ..
        })
    ));

    // Overflow saturates cleanly to u64::MAX.
    let saturated = vec![sample_frame(u64::MAX - 10, 50, u64::MAX)];
    assert!(
        validate_cue_timeline("book-01-act-01", &saturated, PlaybackSpeedMode::Normal1x).is_ok()
    );
}
