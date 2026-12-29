#![forbid(unsafe_code)]
//! Integration tests for offline content-addressed mirror integrity verification
//! and Commercial licensing isolation for audio and art assets.

use ef_card_art_audio_pipeline::{
    CANONICAL_NARRATOR_VOICE_ID, COMMERCIAL_ART_FALLBACK_ID, DistributionProfile, LicenseTag,
    MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT, MirrorGateAssetInput, MirrorGateOutcome, sha256_hex,
    verify_and_gate_mirror_asset,
};

#[test]
fn mirror_gate_blocks_non_commercial_assets_under_commercial_and_routes_fallbacks() {
    assert_eq!(MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT, 2);
    let audio_bytes = b"synthetic-ogg-header-sample";
    let audio_asset = MirrorGateAssetInput {
        asset_id: "voice.kafka.clone.ogg".to_owned(),
        is_audio_asset: true,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: sha256_hex(audio_bytes),
    };

    let comm_audio =
        verify_and_gate_mirror_asset(&audio_asset, audio_bytes, DistributionProfile::Commercial);
    assert_eq!(
        comm_audio.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert!(!comm_audio.direct_asset_allowed);
    assert_eq!(
        comm_audio.resolved_target.as_deref(),
        Some(CANONICAL_NARRATOR_VOICE_ID)
    );
    assert_eq!(comm_audio.decision_digest_hex.len(), 16);

    let nc_audio = verify_and_gate_mirror_asset(
        &audio_asset,
        audio_bytes,
        DistributionProfile::NonCommercial,
    );
    assert_eq!(nc_audio.outcome, MirrorGateOutcome::AllowedDirect);
    assert!(nc_audio.direct_asset_allowed);

    let art_bytes = b"synthetic-card-cg";
    let art_asset = MirrorGateAssetInput {
        asset_id: "art.promo.community_only".to_owned(),
        is_audio_asset: false,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: sha256_hex(art_bytes),
    };
    let comm_art =
        verify_and_gate_mirror_asset(&art_asset, art_bytes, DistributionProfile::Commercial);
    assert_eq!(
        comm_art.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert_eq!(
        comm_art.resolved_target.as_deref(),
        Some(COMMERCIAL_ART_FALLBACK_ID)
    );
}

#[test]
fn mirror_gate_fails_closed_on_sha256_mismatch_and_is_deterministic() {
    let payload = b"original-cleared-bytes";
    let tampered = b"tampered-cleared-bytes";
    let asset = MirrorGateAssetInput {
        asset_id: "art.cleanroom.card01".to_owned(),
        is_audio_asset: false,
        license_tag: LicenseTag::CommercialCleared,
        expected_sha256_hex: sha256_hex(payload),
    };

    let bad = verify_and_gate_mirror_asset(&asset, tampered, DistributionProfile::Commercial);
    assert_eq!(bad.outcome, MirrorGateOutcome::RejectedHashMismatch);
    assert!(!bad.direct_asset_allowed);
    assert_eq!(bad.resolved_target, None);

    let ok1 = verify_and_gate_mirror_asset(&asset, payload, DistributionProfile::Commercial);
    let ok2 = verify_and_gate_mirror_asset(&asset, payload, DistributionProfile::Commercial);
    assert_eq!(ok1, ok2);
    assert_eq!(ok1.outcome, MirrorGateOutcome::AllowedDirect);
}
