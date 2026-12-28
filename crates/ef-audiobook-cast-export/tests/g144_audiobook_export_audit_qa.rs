#![forbid(unsafe_code)]

use ef_audiobook_cast_export::{
    CANONICAL_NARRATOR_UUID, DistributionProfile, VoiceRouteDecision, clamp_audio_cue_window_pure,
    resolve_voice_uuid, run_audiobook_cast_export_showcase,
};

#[test]
fn snapshot_rejects_absolute_encoded_uri_and_unicode_offline_asset_paths() {
    let showcase = run_audiobook_cast_export_showcase();
    let bad_paths = [
        "/etc/passwd",
        "\\windows\\system32\\cfg",
        "C:\\secret\\voice.zip",
        "local_mirror/%2e%2e/escape.zip",
        "local_mirror/%2fescape.zip",
        "local_mirror/%5cescape.zip",
        "local_mirror/nul%00.zip",
        "local_mirror/%252e%252e/double.zip",
        "file:///etc/passwd",
        "data:application/octet-stream,abc",
        "local_mirror/\u{2215}escape.zip",
        "local_mirror/\u{FF0F}escape.zip",
        "local_mirror/\u{202E}voice.zip",
        "local_mirror/\u{200B}voice.zip",
    ];

    for bad in bad_paths {
        let mut tampered = showcase.non_commercial_snapshot.clone();
        tampered.cast_manifest[0].offline_asset_path = Some(bad.to_owned());
        tampered.manifest_sha256 = tampered.compute_payload_sha256().expect("re-sign");
        assert!(
            tampered.validate().is_err(),
            "expected unsafe offline_asset_path rejection for {bad:?}"
        );
    }
}

#[test]
fn commercial_voice_route_and_cue_window_fail_closed() {
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let (resolved, decision) = resolve_voice_uuid(
        DistributionProfile::Commercial,
        true,
        "deadbeef-0000-0000-0000-000000000001",
    );
    assert_eq!(resolved, CANONICAL_NARRATOR_UUID);
    assert_eq!(decision, VoiceRouteDecision::RoutedToCanonicalFallback);

    let (invalid_uuid_resolved, invalid_uuid_decision) =
        resolve_voice_uuid(DistributionProfile::NonCommercial, false, "not-a-uuid");
    assert_eq!(invalid_uuid_resolved, CANONICAL_NARRATOR_UUID);
    assert_eq!(
        invalid_uuid_decision,
        VoiceRouteDecision::RoutedToCanonicalFallback
    );

    let cue = clamp_audio_cue_window_pure(10_000, u64::MAX, u64::MAX, u16::MAX);
    assert_eq!(cue.offset_ms, 10_000);
    assert_eq!(cue.duration_ms, 0);
    assert_eq!(cue.end_ms, 10_000);
    assert_eq!(cue.gain_bps, 10_000);
    assert!(cue.clipped_or_adjusted);
}
