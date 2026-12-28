#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle};
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_UUID, DistributionProfile, MAX_CUE_GAIN_BPS,
    StudioSnapshotV1, VoiceRouteDecision, clamp_audio_cue_window_pure, enforce_cast_licensing,
    export_studio_snapshot, is_valid_uuid_shape, resolve_voice_uuid,
};

fn base_bundle() -> HsrAudioManifestBundle {
    HsrAudioManifestBundle::embedded_default()
}

#[test]
fn snapshot_validate_rejects_tampered_fallback_uuid_under_commercial() {
    let bundle = base_bundle();
    let mut snap = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial export succeeds");
    let cloned = snap
        .cast_manifest
        .iter_mut()
        .find(|m| m.non_commercial_only)
        .expect("at least one cloned member");
    cloned.fallback_voice_id = "11111111-2222-3333-4444-555555555555".to_owned();
    snap.manifest_sha256 = snap.compute_payload_sha256().expect("re-sign checksum");

    assert!(matches!(
        snap.validate(),
        Err(AudiobookExportError::CommercialGateBlocked { .. })
    ));
}

#[test]
fn snapshot_validate_rejects_encoded_colon_double_encoding_and_drive_relative_paths() {
    let bundle = base_bundle();
    let bad_paths = [
        "local_mirror/voices/a%3ab.voicebox.zip",
        "local_mirror/voices/%252e%252e/secret.zip",
        "local_mirror/voices/a%25b.voicebox.zip",
        "C:secret.voicebox.zip",
        "local_mirror/\u{202E}voices/stelle.voicebox.zip",
    ];
    for bad in bad_paths {
        let mut snap: StudioSnapshotV1 = export_studio_snapshot(
            &bundle,
            "doomsday_beast",
            DistributionProfile::NonCommercial,
            None,
        )
        .expect("non-commercial export");
        snap.cast_manifest[0].offline_asset_path = Some(bad.to_owned());
        snap.manifest_sha256 = snap.compute_payload_sha256().expect("re-sign checksum");
        assert!(
            snap.validate().is_err(),
            "expected unsafe asset path rejection for `{bad}`"
        );
    }
}

#[test]
fn commercial_licensing_blocks_cloned_voice_missing_fallback_or_prompt() {
    let bundle = base_bundle();
    let mut cast: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    let stelle = cast
        .iter_mut()
        .find(|c| c.id == "stelle")
        .expect("stelle cast entry");
    stelle.design_prompt = "   ".to_owned();
    assert!(matches!(
        enforce_cast_licensing(&cast, DistributionProfile::Commercial),
        Err(AudiobookExportError::MissingDesignPrompt { .. })
    ));

    let mut cast2: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    let stelle2 = cast2
        .iter_mut()
        .find(|c| c.id == "stelle")
        .expect("stelle cast entry");
    stelle2.fallback_voice_id = "deadbeef-0000-0000-0000-000000000000".to_owned();
    assert!(matches!(
        enforce_cast_licensing(&cast2, DistributionProfile::Commercial),
        Err(AudiobookExportError::InvalidFallbackNarrator { .. })
    ));
}

#[test]
fn pure_voice_route_and_cue_window_clamp_stay_closed_and_bounded() {
    assert!(is_valid_uuid_shape(CANONICAL_NARRATOR_UUID));
    assert!(!is_valid_uuid_shape("not-a-uuid"));

    let (uuid, decision) = resolve_voice_uuid(
        DistributionProfile::Commercial,
        true,
        "12345678-1234-1234-1234-1234567890ab",
    );
    assert_eq!(uuid, CANONICAL_NARRATOR_UUID);
    assert_eq!(decision, VoiceRouteDecision::RoutedToCanonicalFallback);

    let (bad_uuid, bad_decision) =
        resolve_voice_uuid(DistributionProfile::NonCommercial, false, "invalid");
    assert_eq!(bad_uuid, CANONICAL_NARRATOR_UUID);
    assert_eq!(bad_decision, VoiceRouteDecision::RoutedToCanonicalFallback);

    let cue = clamp_audio_cue_window_pure(1_000, 900, 500, u16::MAX);
    assert_eq!(cue.offset_ms, 900);
    assert_eq!(cue.duration_ms, 100);
    assert_eq!(cue.end_ms, 1_000);
    assert_eq!(cue.gain_bps, MAX_CUE_GAIN_BPS);
    assert!(cue.clipped_or_adjusted);
}
