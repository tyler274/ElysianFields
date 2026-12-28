#![forbid(unsafe_code)]

use ef_audio_playback_bridge::HsrAudioManifestBundle;
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_SPEAKER_ID, CANONICAL_NARRATOR_UUID,
    DistributionProfile, MAX_CUE_GAIN_BPS, StudioSnapshotV1, VoiceRouteDecision,
    clamp_audio_cue_window_pure, enforce_cast_licensing, export_studio_snapshot,
    resolve_voice_uuid,
};

#[test]
fn commercial_cast_export_enforces_narrator_uuid_and_fails_closed() {
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let bundle = HsrAudioManifestBundle::embedded_default();
    let cast_slice: Vec<_> = bundle.cast.values().cloned().collect();
    let audit = enforce_cast_licensing(&cast_slice, DistributionProfile::Commercial)
        .expect("commercial licensing audit succeeds");
    assert!(audit.passed);
    let narrator = audit
        .decisions
        .iter()
        .find(|d| d.speaker_id == CANONICAL_NARRATOR_SPEAKER_ID)
        .expect("narrator decision exists");
    assert_eq!(narrator.resolved_voice_id, CANONICAL_NARRATOR_UUID);
    assert!(!narrator.non_commercial_only);

    let snap: StudioSnapshotV1 = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot exports cleanly");
    assert!(snap.validate().is_ok());
    assert_eq!(snap.narrator_voice_id, CANONICAL_NARRATOR_UUID);
    for member in &snap.cast_manifest {
        if member.non_commercial_only {
            assert_eq!(member.fallback_voice_id, CANONICAL_NARRATOR_UUID);
            assert!(member.offline_asset_path.is_none());
        }
    }

    // Tampered checksum must fail closed.
    let mut bad_snap = snap.clone();
    bad_snap.manifest_sha256 = "0".repeat(64);
    assert!(bad_snap.validate().is_err());

    // Tampered narrator UUID must fail closed.
    let mut bad_narr = snap;
    bad_narr.narrator_voice_id = "11111111-2222-3333-4444-555555555555".to_owned();
    bad_narr.manifest_sha256 = bad_narr.compute_payload_sha256().expect("re-sign checksum");
    assert!(matches!(
        bad_narr.validate(),
        Err(AudiobookExportError::InvalidNarratorUuid { .. })
    ));
}

#[test]
fn voice_uuid_routing_and_cue_window_clamping_stay_bounded() {
    let (resolved, decision) =
        resolve_voice_uuid(DistributionProfile::Commercial, true, "not-a-valid-uuid");
    assert_eq!(decision, VoiceRouteDecision::RoutedToCanonicalFallback);
    assert_eq!(resolved, CANONICAL_NARRATOR_UUID);

    let (resolved_clone, decision_clone) = resolve_voice_uuid(
        DistributionProfile::Commercial,
        true,
        "11111111-2222-3333-4444-555555555555",
    );
    assert_eq!(
        decision_clone,
        VoiceRouteDecision::RoutedToCanonicalFallback
    );
    assert_eq!(resolved_clone, CANONICAL_NARRATOR_UUID);

    let clamped = clamp_audio_cue_window_pure(10_000, u64::MAX, u64::MAX, u16::MAX);
    assert!(clamped.gain_bps <= MAX_CUE_GAIN_BPS);
    assert!(clamped.end_ms >= clamped.offset_ms);
    assert!(clamped.end_ms <= clamped.track_duration_ms);
    assert!(clamped.clipped_or_adjusted);
}
