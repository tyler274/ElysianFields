//! G144.36 QA audit suite for `ef-card-art-audio-pipeline`:
//! - Relative mirror path traversal, double percent-encoding, Unicode separators, URI schemes, C1 control chars
//! - Offline SHA-256 verification and fail-closed Commercial fallback routing to canonical narrator UUID
//! - Deterministic Git-LFS deduplication and pointer formatting

#![forbid(unsafe_code)]

use ef_card_art_audio_pipeline::{
    AssetKind, AssetPipelineError, CANONICAL_NARRATOR_VOICE_ID, COMMERCIAL_ART_FALLBACK_ID,
    DistributionProfile, LicenseTag, LocalMirrorManifest, MirrorGateAssetInput, MirrorGateOutcome,
    generate_git_lfs_manifest, sha256_hex, validate_relative_path, verify_and_gate_mirror_asset,
};

#[test]
fn validate_relative_path_blocks_double_encoding_uri_schemes_and_unicode_controls() {
    validate_relative_path("local_mirror/audio/ost/track.ogg").expect("valid posix path");

    let bad_paths = [
        "",
        "/etc/passwd",
        "local_mirror/../secret.wav",
        "local_mirror\\secret.wav",
        "local_mirror/%2e%2e/secret.wav",
        "local_mirror/%252e%252e/secret.wav",
        "local_mirror/%252froot.wav",
        "local_mirror/%255croot.wav",
        "local_mirror/%00.wav",
        "local_mirror/%2500.wav",
        "local_mirror/a%3ab.wav",
        "local_mirror/a\u{2044}b.wav",
        "local_mirror/a\u{FF0F}b.wav",
        "local_mirror/a\u{FF3C}b.wav",
        "local_mirror/a\u{0085}b.wav",
        "local_mirror/%c2%85b.wav",
        "local_mirror/https://example.invalid/x.ogg",
        "data:audio/wav;base64,AAAA",
        "C:/windows/win.ini",
        "%25%25%25%25%25%252e",
    ];
    for path in bad_paths {
        assert!(
            matches!(
                validate_relative_path(path),
                Err(AssetPipelineError::InvalidPath { .. })
            ),
            "expected InvalidPath for {path:?}"
        );
    }
}

#[test]
fn mirror_commercial_gate_verifies_digest_and_routes_fallback_to_canonical_narrator() {
    let payload = b"offline-voice-bytes-g144";
    let digest = sha256_hex(payload);

    let voice = MirrorGateAssetInput {
        asset_id: "voice.stelle.clip".to_owned(),
        is_audio_asset: true,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest.clone(),
    };
    let commercial = verify_and_gate_mirror_asset(&voice, payload, DistributionProfile::Commercial);
    assert_eq!(
        commercial.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert!(!commercial.direct_asset_allowed);
    assert_eq!(
        commercial.resolved_target.as_deref(),
        Some(CANONICAL_NARRATOR_VOICE_ID)
    );
    assert_eq!(
        CANONICAL_NARRATOR_VOICE_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let tampered =
        verify_and_gate_mirror_asset(&voice, b"tampered", DistributionProfile::NonCommercial);
    assert_eq!(tampered.outcome, MirrorGateOutcome::RejectedHashMismatch);
    assert_eq!(tampered.resolved_target, None);

    let art = MirrorGateAssetInput {
        asset_id: "art.nc.sample".to_owned(),
        is_audio_asset: false,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest,
    };
    let art_comm = verify_and_gate_mirror_asset(&art, payload, DistributionProfile::Commercial);
    assert_eq!(
        art_comm.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert_eq!(
        art_comm.resolved_target.as_deref(),
        Some(COMMERCIAL_ART_FALLBACK_ID)
    );

    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let lfs_a = generate_git_lfs_manifest(&mirror, 0);
    let lfs_b = generate_git_lfs_manifest(&mirror, 0);
    assert_eq!(lfs_a, lfs_b);
    assert!(!lfs_a.pointers.is_empty());
    assert!(mirror.entries_by_kind(AssetKind::VoiceWav24k).len() >= 2);
}
