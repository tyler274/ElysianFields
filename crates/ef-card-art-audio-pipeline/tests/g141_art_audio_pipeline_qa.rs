//! G141 integration QA tests for `ef-card-art-audio-pipeline` covering
//! SHA-256 mirror integrity, duplicate/path rejections, audio Commercial
//! fallback routing, boss phase transition validation, and digest sensitivity.

#![forbid(unsafe_code)]

use ef_card_art_audio_pipeline::{
    AssetKind, AssetPipelineError, BossPhaseCrossfadeSpec, CANONICAL_NARRATOR_VOICE_ID,
    DistributionProfile, LicenseTag, LocalMirrorManifest, MirrorAssetEntry, MirrorGateAssetInput,
    MirrorGateOutcome, MirrorResolutionMode, build_boss_phase_crossfade, sha256_hex,
    validate_relative_path, validate_sha256_hex, verify_and_gate_mirror_asset,
};

#[test]
fn mirror_manifest_rejects_duplicates_bad_sha_and_verifies_payload_bytes() {
    let mut manifest = LocalMirrorManifest::new("local_mirror/").expect("manifest");
    assert_eq!(manifest.mirror_root, "local_mirror");

    let payload = b"deterministic-voice-bytes";
    let digest = sha256_hex(payload);
    let entry = MirrorAssetEntry {
        asset_id: "voice.probe".to_owned(),
        kind: AssetKind::VoiceWav24k,
        sha256: digest.clone(),
        byte_len: payload.len() as u64,
        logical_path: "local_mirror/audio/voice/probe.wav".to_owned(),
        mime_type: "audio/wav".to_owned(),
        sample_rate_hz: Some(24_000),
        dimensions: None,
        license_tag: LicenseTag::NonCommercialOnly,
    };
    manifest.register(entry.clone()).expect("register entry");
    assert!(matches!(
        manifest.register(entry.clone()),
        Err(AssetPipelineError::DuplicateAssetEntry { .. })
    ));

    // Uppercase SHA-256 is rejected by validate_sha256_hex.
    assert!(matches!(
        validate_sha256_hex("voice.probe", &digest.to_ascii_uppercase()),
        Err(AssetPipelineError::InvalidSha256 { .. })
    ));

    // Short digest falls back safely to "00" prefix in content_addressed_path.
    let mut short_entry = entry;
    short_entry.sha256 = "x".to_owned();
    assert_eq!(
        short_entry.content_addressed_path("local_mirror/"),
        "local_mirror/sha256/00/x"
    );

    // Control characters and backslashes rejected in relative paths.
    assert!(validate_relative_path("a\\b.png").is_err());
    assert!(validate_relative_path("a/\nb.png").is_err());

    // Exact bytes verify cleanly; single-byte tamper fails closed.
    let ok = manifest
        .resolve(
            "voice.probe",
            AssetKind::VoiceWav24k,
            Some(&digest),
            MirrorResolutionMode::FailClosed,
            Some(payload),
        )
        .expect("matching payload resolves");
    assert!(matches!(
        ok,
        ef_card_art_audio_pipeline::ResolvedMirrorAsset::Found {
            hash_verified_bytes: true,
            ..
        }
    ));

    assert!(matches!(
        manifest.resolve(
            "voice.probe",
            AssetKind::VoiceWav24k,
            Some(&digest),
            MirrorResolutionMode::FailClosed,
            Some(b"tampered-voice-bytes"),
        ),
        Err(AssetPipelineError::Sha256Mismatch { .. })
    ));

    let wrong_expected = sha256_hex(b"other");
    assert!(matches!(
        manifest.resolve(
            "voice.probe",
            AssetKind::VoiceWav24k,
            Some(&wrong_expected),
            MirrorResolutionMode::FailClosed,
            None,
        ),
        Err(AssetPipelineError::Sha256Mismatch { .. })
    ));
}

#[test]
fn verify_and_gate_audio_routes_to_canonical_narrator_and_rejects_hash_mismatch() {
    let payload = b"sample-cloned-ogg-bytes";
    let digest = sha256_hex(payload);
    let audio_input = MirrorGateAssetInput {
        asset_id: "voice.cloned.ogg".to_owned(),
        is_audio_asset: true,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest.clone(),
    };

    let comm = verify_and_gate_mirror_asset(&audio_input, payload, DistributionProfile::Commercial);
    assert_eq!(comm.outcome, MirrorGateOutcome::CommercialFallbackRerouted);
    assert!(!comm.direct_asset_allowed);
    assert_eq!(
        comm.resolved_target.as_deref(),
        Some(CANONICAL_NARRATOR_VOICE_ID)
    );
    assert_eq!(comm.decision_digest_hex.len(), 16);

    let nc =
        verify_and_gate_mirror_asset(&audio_input, payload, DistributionProfile::NonCommercial);
    assert_eq!(nc.outcome, MirrorGateOutcome::AllowedDirect);
    assert!(nc.direct_asset_allowed);
    assert_eq!(nc.resolved_target.as_deref(), Some("voice.cloned.ogg"));
    assert_ne!(comm.decision_digest_hex, nc.decision_digest_hex);

    // Hash mismatch fails closed under BOTH profiles.
    for profile in [
        DistributionProfile::Commercial,
        DistributionProfile::NonCommercial,
    ] {
        let bad = verify_and_gate_mirror_asset(&audio_input, b"corrupted", profile);
        assert_eq!(bad.outcome, MirrorGateOutcome::RejectedHashMismatch);
        assert!(!bad.direct_asset_allowed);
        assert_eq!(bad.resolved_target, None);
    }

    // Uppercase expected SHA-256 hex is rejected consistently with validate_sha256_hex.
    let mut upper = audio_input;
    upper.expected_sha256_hex = digest.to_ascii_uppercase();
    let upper_res = verify_and_gate_mirror_asset(&upper, payload, DistributionProfile::Commercial);
    assert_eq!(upper_res.outcome, MirrorGateOutcome::RejectedHashMismatch);
    assert!(!upper_res.direct_asset_allowed);
    assert_eq!(upper_res.resolved_target, None);
}

#[test]
fn boss_phase_crossfade_rejects_invalid_phase_progression() {
    for (from_phase, to_phase) in [(0, 1), (1, 1), (2, 1)] {
        let res = build_boss_phase_crossfade(BossPhaseCrossfadeSpec {
            transition_id: "xfade.invalid".to_owned(),
            from_phase,
            to_phase,
            motif: "phase_shift".to_owned(),
            from_stems: Vec::new(),
            to_stems: Vec::new(),
            fade_out_ms: 400,
            fade_in_ms: 300,
            vocal_drop_offset_ms: None,
        });
        assert!(matches!(
            res,
            Err(AssetPipelineError::InvalidPhaseTransition { .. })
        ));
    }

    let valid = build_boss_phase_crossfade(BossPhaseCrossfadeSpec {
        transition_id: "xfade.valid".to_owned(),
        from_phase: 1,
        to_phase: 2,
        motif: "phase_shift".to_owned(),
        from_stems: Vec::new(),
        to_stems: Vec::new(),
        fade_out_ms: 400,
        fade_in_ms: 300,
        vocal_drop_offset_ms: Some(120),
    })
    .expect("valid transition");
    assert!(valid.beat_sync_quantize);
    assert_eq!(valid.ducking_db, -6.0);
}
