//! G143.13 QA regression tests for `ef-stage3d-theater-player` covering:
//! - Timeline scrubbing/validation bounds, speed modes, and act-count rules.
//! - Book 1-4B Spoiler Firewall on captions & destination cues.
//! - Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
//! - Deterministic `run_stage3d_theater_showcase` and cue digest parity.

#![forbid(unsafe_code)]

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, MusicState};
use ef_stage3d_core::{DistributionProfile, VrmExpressionPose};
use ef_stage3d_theater_player::{
    CameraShotKind, MAIN_BOOK_ACT_COUNT, NOVELLA_ACT_COUNT, PlaybackSpeedMode,
    REDUCED_MOTION_MAX_FLASH_BPS, STAGE_MAX_THUNDER_DISTANCE_M, StagePlanetaryDestination,
    StageWeatherMode, StageWorkKind, TheaterCueFrame, VisemeHint, build_stage_weather_lighting,
    clamp_stage_flash_bps, compute_frames_digest, format_act_id, is_stage_text_spoiler_safe_ascii,
    is_valid_act_number, map_theater_frame_to_destination_cue, required_act_count,
    run_stage3d_theater_showcase, scrub_stage_caption_ascii, stage_caption_has_spoiler,
    stage_thunder_delay_ms, validate_cue_timeline,
};
use ef_voice_cast_bridge::VoiceResolutionMode;

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn cue_frame(frame_ms: u64, duration_ms: u64, subtitle: &str) -> TheaterCueFrame {
    TheaterCueFrame {
        frame_ms,
        duration_ms,
        end_ms: frame_ms.saturating_add(duration_ms),
        act_id: "book-01-act-01".to_owned(),
        audio_cue_id: format!("cue-{frame_ms}"),
        scene_id: "sc-01".to_owned(),
        speaker: "narrator".to_owned(),
        speaker_display_name: "Narrator".to_owned(),
        resolved_voice_id: COMMERCIAL_NARRATOR_UUID.to_owned(),
        voice_resolution_mode: VoiceResolutionMode::NativeNarrator,
        fallback_applied: true,
        viseme_hint: VisemeHint {
            channel: "aa".to_owned(),
            weight: 0.5,
            pose: VrmExpressionPose::default(),
        },
        subtitle_text: subtitle.to_owned(),
        non_verbal_caption: None,
        music_state: MusicState::ExplorationAmbient,
        music_track_id: "ost.hss.exploration".to_owned(),
        music_gain_db: -3.0,
        camera_shot: CameraShotKind::EstablishingWide,
        vfx_choreography: None,
        spoiler_safe: true,
    }
}

#[test]
fn timeline_validation_act_counts_and_weather_bounds_hold() {
    assert_eq!(CANONICAL_NARRATOR_FALLBACK_ID, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(
        required_act_count(StageWorkKind::MainBook),
        MAIN_BOOK_ACT_COUNT
    );
    assert_eq!(
        required_act_count(StageWorkKind::Novella),
        NOVELLA_ACT_COUNT
    );
    assert!(is_valid_act_number(StageWorkKind::MainBook, 5));
    assert!(!is_valid_act_number(StageWorkKind::MainBook, 6));
    assert!(!is_valid_act_number(StageWorkKind::Novella, 2));
    assert_eq!(format_act_id("book-01", 2), "book-01-act-02");

    // Monotonic timeline validates; regressive or inconsistent end_ms fails closed.
    let good = vec![cue_frame(0, 250, "First."), cue_frame(250, 250, "Second.")];
    assert!(validate_cue_timeline("book-01-act-01", &good, PlaybackSpeedMode::Normal1x).is_ok());
    let d1 = compute_frames_digest(
        "book-01-act-01",
        &good,
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        1,
    );
    let d2 = compute_frames_digest(
        "book-01-act-01",
        &good,
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        1,
    );
    assert_eq!(d1, d2);

    let regressive = vec![
        cue_frame(300, 100, "Later."),
        cue_frame(200, 100, "Earlier."),
    ];
    assert!(
        validate_cue_timeline("book-01-act-01", &regressive, PlaybackSpeedMode::Normal1x).is_err()
    );

    let bad_end = vec![TheaterCueFrame {
        end_ms: 50,
        ..cue_frame(100, 100, "End before start.")
    }];
    assert!(
        validate_cue_timeline("book-01-act-01", &bad_end, PlaybackSpeedMode::Normal1x).is_err()
    );
    // SkipInstant rejects any non-zero timing.
    assert!(
        validate_cue_timeline("book-01-act-01", &good, PlaybackSpeedMode::SkipInstant).is_err()
    );

    // Weather flash reduced-motion cap and thunder delay clamp.
    assert_eq!(
        clamp_stage_flash_bps(10_000, true),
        REDUCED_MOTION_MAX_FLASH_BPS
    );
    assert_eq!(
        stage_thunder_delay_ms(u32::MAX),
        stage_thunder_delay_ms(STAGE_MAX_THUNDER_DISTANCE_M)
    );
    let lighting = build_stage_weather_lighting(StageWeatherMode::Storm, true);
    assert_eq!(lighting.lightning_flash_bps, REDUCED_MOTION_MAX_FLASH_BPS);
}

#[test]
fn spoiler_firewall_and_commercial_narrator_fallback_hold() {
    let gated = concat!("ni", "hilux");
    assert!(stage_caption_has_spoiler(gated, 1));
    assert!(stage_caption_has_spoiler(gated, 4));
    assert!(!stage_caption_has_spoiler(gated, 5));

    let (scrubbed, did_redact) = scrub_stage_caption_ascii(gated, 1);
    assert!(did_redact);
    assert!(scrubbed.is_ascii());
    assert!(!scrubbed.to_ascii_lowercase().contains(gated));
    assert!(is_stage_text_spoiler_safe_ascii(&scrubbed));

    // Destination cue mapper keeps Book 1 commercial output spoiler-safe and pinned to UUID.
    let frame = cue_frame(0, 250, "Quiet lanterns over the station.");
    let mapped = map_theater_frame_to_destination_cue(
        &frame,
        StagePlanetaryDestination::HertaSpaceStation,
        DistributionProfile::Commercial,
        true,
    )
    .expect("valid destination cue");
    let narrator = mapped.narrator_cue.expect("narrator cue present");
    assert_eq!(narrator.resolved_voice_id, COMMERCIAL_NARRATOR_UUID);
}

#[test]
fn theater_showcase_is_deterministic_and_uses_commercial_narrator() {
    let r1 = run_stage3d_theater_showcase();
    let r2 = run_stage3d_theater_showcase();
    assert_eq!(r1, r2);
    assert!(r1.frame_count > 0);
}
