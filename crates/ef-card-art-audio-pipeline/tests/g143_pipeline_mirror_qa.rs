#![forbid(unsafe_code)]

use ef_card_art_audio_pipeline::{
    AssetKind, CANONICAL_NARRATOR_VOICE_ID, COMMERCIAL_ART_FALLBACK_ID, DistributionProfile,
    LicenseTag, MirrorGateAssetInput, MirrorGateOutcome, build_procedural_placeholder, sha256_hex,
    validate_relative_path, verify_and_gate_mirror_asset,
};

#[test]
fn mirror_path_validator_rejects_encoded_traversal_drive_prefix_and_empty_segments() {
    for bad in [
        "art/%2e%2e/secret.png",
        "art/%2E%2E/secret.png",
        "art/foo%2fbar.png",
        "art/foo%5cbar.png",
        "art/foo%00bar.png",
        "C:/windows/system32.dll",
        "file://etc/passwd",
        "art//double.png",
        "./relative/dot.png",
        "art/./nested.png",
    ] {
        assert!(
            validate_relative_path(bad).is_err(),
            "expected invalid path rejection for {bad:?}"
        );
    }

    assert!(validate_relative_path("local_mirror/art/cards/card_001.png").is_ok());
}

#[test]
fn mirror_digest_delegates_to_core_and_gates_commercial_art_and_audio() {
    let payload = b"offline-art-bytes-g143";
    let digest = sha256_hex(payload);
    assert_eq!(digest, ef_core::digest::sha256_hex(payload));

    let art_asset = MirrorGateAssetInput {
        asset_id: "art.card.g143".to_owned(),
        is_audio_asset: false,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest.clone(),
    };
    let comm_art =
        verify_and_gate_mirror_asset(&art_asset, payload, DistributionProfile::Commercial);
    assert_eq!(
        comm_art.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert!(!comm_art.direct_asset_allowed);
    assert_eq!(
        comm_art.resolved_target.as_deref(),
        Some(COMMERCIAL_ART_FALLBACK_ID)
    );

    let tampered_art = verify_and_gate_mirror_asset(
        &art_asset,
        b"corrupt-bytes",
        DistributionProfile::Commercial,
    );
    assert_eq!(
        tampered_art.outcome,
        MirrorGateOutcome::RejectedHashMismatch
    );
    assert_eq!(tampered_art.resolved_target, None);

    let audio_asset = MirrorGateAssetInput {
        asset_id: "voice.g143.ogg".to_owned(),
        is_audio_asset: true,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest,
    };
    let comm_audio =
        verify_and_gate_mirror_asset(&audio_asset, payload, DistributionProfile::Commercial);
    assert_eq!(
        comm_audio.resolved_target.as_deref(),
        Some(CANONICAL_NARRATOR_VOICE_ID)
    );

    let ph_a = build_procedural_placeholder("art.card.g143", AssetKind::CardArtCg);
    let ph_b = build_procedural_placeholder("art.card.g143", AssetKind::CardArtCg);
    assert_eq!(ph_a, ph_b);
}
