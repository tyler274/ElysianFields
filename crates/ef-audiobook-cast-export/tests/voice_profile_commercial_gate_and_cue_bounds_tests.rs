//! Integration tests for
//! `ef_audiobook_cast_export::voice_profile_commercial_gate_and_cue_bounds`.

use ef_audiobook_cast_export::{
    AUDIO_CAST_BOUNDS_KANI_HARNESS_COUNT, CANONICAL_NARRATOR_UUID, DEFAULT_CUE_GAIN_BPS,
    DistributionProfile, MAX_CUE_GAIN_BPS, MIN_CUE_GAIN_BPS, VoiceRouteDecision,
    clamp_audio_cue_window_pure, clamp_cue_gain_bps_pure, is_valid_uuid_shape, resolve_voice_uuid,
};

const SAMPLE_VOICE_UUID: &str = "11111111-2222-3333-4444-555555555555";

#[test]
fn commercial_voice_gate_preserves_canonical_narrator_fallback() {
    assert_eq!(AUDIO_CAST_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_valid_uuid_shape(CANONICAL_NARRATOR_UUID));
    assert!(is_valid_uuid_shape(SAMPLE_VOICE_UUID));
    assert!(!is_valid_uuid_shape("not-a-uuid"));

    // Commercial fails closed on non_commercial_only cloned voice.
    let (uuid, decision) =
        resolve_voice_uuid(DistributionProfile::Commercial, true, SAMPLE_VOICE_UUID);
    assert_eq!(uuid, CANONICAL_NARRATOR_UUID);
    assert_eq!(decision, VoiceRouteDecision::RoutedToCanonicalFallback);

    // Commercial approves licensed original voice.
    let (orig_uuid, orig_dec) =
        resolve_voice_uuid(DistributionProfile::Commercial, false, SAMPLE_VOICE_UUID);
    assert_eq!(orig_uuid, SAMPLE_VOICE_UUID);
    assert_eq!(orig_dec, VoiceRouteDecision::ApprovedOriginal);

    // NonCommercial permits cloned voice when UUID is valid.
    let (nc_uuid, nc_dec) =
        resolve_voice_uuid(DistributionProfile::NonCommercial, true, SAMPLE_VOICE_UUID);
    assert_eq!(nc_uuid, SAMPLE_VOICE_UUID);
    assert_eq!(nc_dec, VoiceRouteDecision::ApprovedNonCommercialClone);

    // Malformed UUID always routes to canonical narrator fallback.
    let (bad_uuid, bad_dec) = resolve_voice_uuid(DistributionProfile::NonCommercial, false, "bad");
    assert_eq!(bad_uuid, CANONICAL_NARRATOR_UUID);
    assert_eq!(bad_dec, VoiceRouteDecision::RoutedToCanonicalFallback);
}

#[test]
fn audio_cue_window_and_gain_stay_inside_track_bounds() {
    assert_eq!(MIN_CUE_GAIN_BPS, 0);
    assert_eq!(DEFAULT_CUE_GAIN_BPS, 8_000);
    assert_eq!(MAX_CUE_GAIN_BPS, 10_000);
    assert_eq!(clamp_cue_gain_bps_pure(25_000), MAX_CUE_GAIN_BPS);

    let clean = clamp_audio_cue_window_pure(120_000, 10_000, 30_000, 8_000);
    assert!(!clean.clipped_or_adjusted);
    assert_eq!(clean.end_ms, 40_000);

    let clipped = clamp_audio_cue_window_pure(60_000, 50_000, 25_000, 15_000);
    assert!(clipped.clipped_or_adjusted);
    assert_eq!(clipped.offset_ms, 50_000);
    assert_eq!(clipped.duration_ms, 10_000);
    assert_eq!(clipped.end_ms, 60_000);
    assert_eq!(clipped.gain_bps, MAX_CUE_GAIN_BPS);

    let past_end = clamp_audio_cue_window_pure(30_000, 99_000, 5_000, 5_000);
    assert!(past_end.clipped_or_adjusted);
    assert_eq!(past_end.offset_ms, 30_000);
    assert_eq!(past_end.duration_ms, 0);
    assert_eq!(past_end.end_ms, 30_000);
}
